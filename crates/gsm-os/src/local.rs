//! The connection between the daemon and its clients on this computer (ADR 0001).
//!
//! This module carries frames of bytes. `gsm-core` changes the messages into bytes and back.
//! Only the same user can connect, and a game server cannot connect.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gsm_core::message::MAX_MESSAGE_BYTES;
use interprocess::local_socket::tokio::{self as socket, prelude::*};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::channel;

/// The number of bytes of the length prefix.
const PREFIX: usize = size_of::<u32>();

/// The location where the daemon listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address(PathBuf);

impl Address {
    /// The address of the daemon of this user.
    ///
    /// `variable` supplies the environment variables.
    ///
    /// # Errors
    ///
    /// On Linux, `XDG_RUNTIME_DIR` must contain an absolute path.
    #[cfg(target_os = "linux")]
    pub fn of_user(variable: impl Fn(&str) -> Option<OsString>) -> io::Result<Self> {
        variable("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| Self(path.join("gsm/daemon.sock")))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "the environment variable `XDG_RUNTIME_DIR` does not contain an absolute path",
                )
            })
    }

    /// The address of the daemon of this user.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system if it does not supply the identity of the user.
    #[cfg(windows)]
    pub fn of_user(_: impl Fn(&str) -> Option<OsString>) -> io::Result<Self> {
        let user = crate::system::Sid::of_user()?;
        Ok(Self(PathBuf::from(format!(r"\\.\pipe\gsm-{user}"))))
    }

    /// The address as a path.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// The daemon side of the connection.
#[derive(Debug)]
pub struct Listener {
    listener: socket::Listener,
    #[cfg(target_os = "linux")]
    _lock: std::fs::File,
}

impl Listener {
    /// Starts to listen.
    ///
    /// # Errors
    ///
    /// The error kind is [`io::ErrorKind::AddrInUse`] if a different daemon of this user operates.
    #[cfg(target_os = "linux")]
    pub fn bind(address: &Address) -> io::Result<Self> {
        let path = address.as_path();
        if let Some(directory) = path.parent() {
            crate::private::create_directory(directory)?;
        }
        // The operating system removes the lock when the daemon stops, also after a failure.
        // Thus, the daemon can safely remove a socket that an earlier daemon left.
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => io::ErrorKind::AddrInUse.into(),
            std::fs::TryLockError::Error(error) => error,
        })?;
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        Ok(Self {
            listener: channel::listen(path, None)?,
            _lock: lock,
        })
    }

    /// Starts to listen.
    ///
    /// # Errors
    ///
    /// The error kind is [`io::ErrorKind::AddrInUse`] if a different program already uses the name.
    #[cfg(windows)]
    pub fn bind(address: &Address) -> io::Result<Self> {
        let listener = channel::listen(address.as_path(), None).map_err(|error| {
            // Windows reports a second listener with this error.
            if error.kind() == io::ErrorKind::PermissionDenied {
                io::ErrorKind::AddrInUse.into()
            } else {
                error
            }
        })?;
        Ok(Self { listener })
    }

    /// Waits for the next client.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system. The daemon can call this function again.
    pub async fn accept(&self) -> io::Result<Connection> {
        Ok(Connection::new(self.listener.accept().await?))
    }
}

/// One connection between the daemon and a client. Drop the two parts to close it.
#[derive(Debug)]
pub struct Connection {
    /// Sends frames to the other side.
    pub sender: Sender,
    /// Receives frames from the other side.
    pub receiver: Receiver,
}

impl Connection {
    fn new(stream: socket::Stream) -> Self {
        let stream = Arc::new(stream);
        Self {
            sender: Sender(Arc::clone(&stream)),
            receiver: Receiver {
                stream,
                buffer: Vec::new(),
            },
        }
    }

    /// Connects to the daemon.
    ///
    /// # Errors
    ///
    /// Returns an error if no daemon operates, or if a different user owns the address.
    pub async fn connect(address: &Address) -> io::Result<Self> {
        let stream = channel::connect(address.as_path()).await?;
        // A different user can make a pipe with this name before the daemon starts.
        // On Linux, only this user can write into the directory of the socket.
        #[cfg(windows)]
        {
            let socket::Stream::NamedPipe(pipe) = &stream;
            crate::system::rights::require_owner(pipe, &crate::system::Sid::of_user()?)?;
        }
        Ok(Self::new(stream))
    }
}

/// Sends frames.
#[derive(Debug)]
pub struct Sender(Arc<socket::Stream>);

impl Sender {
    /// Sends one frame.
    ///
    /// # Errors
    ///
    /// Returns an error if the frame is larger than [`MAX_MESSAGE_BYTES`], or if the other side closed the connection.
    pub async fn send(&mut self, frame: &[u8]) -> io::Result<()> {
        let length = u32::try_from(frame.len())
            .ok()
            .filter(|_| frame.len() <= MAX_MESSAGE_BYTES)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, TOO_LARGE))?;
        // One write operation is faster than two, and the frame stays complete.
        let mut bytes = Vec::with_capacity(PREFIX + frame.len());
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(frame);
        (&*self.0).write_all(&bytes).await
    }
}

/// Receives frames.
#[derive(Debug)]
pub struct Receiver {
    stream: Arc<socket::Stream>,
    buffer: Vec<u8>,
}

impl Receiver {
    /// Waits for the next frame. The result is `None` if the other side closed the connection.
    ///
    /// The caller can stop this function at each time and call it again. It loses no data.
    ///
    /// # Errors
    ///
    /// Returns an error if a frame is too large or not complete. Close the connection then.
    pub async fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        loop {
            if let Some(frame) = take_frame(&mut self.buffer)? {
                return Ok(Some(frame));
            }
            if (&*self.stream).read_buf(&mut self.buffer).await? == 0 {
                return if self.buffer.is_empty() {
                    Ok(None)
                } else {
                    Err(io::ErrorKind::UnexpectedEof.into())
                };
            }
        }
    }
}

const TOO_LARGE: &str = "the message is larger than 1 MiB";

/// Removes the first frame from the buffer if it is complete.
fn take_frame(buffer: &mut Vec<u8>) -> io::Result<Option<Vec<u8>>> {
    let Some(prefix) = buffer.first_chunk::<PREFIX>() else {
        return Ok(None);
    };
    let length = usize::try_from(u32::from_le_bytes(*prefix))
        .ok()
        .filter(|length| *length <= MAX_MESSAGE_BYTES)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, TOO_LARGE))?;
    let end = PREFIX + length;
    if buffer.len() < end {
        return Ok(None);
    }
    let rest = buffer.split_off(end);
    let mut frame = std::mem::replace(buffer, rest);
    frame.drain(..PREFIX);
    Ok(Some(frame))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_can_arrive_in_parts() {
        let mut buffer = Vec::new();
        for byte in [3, 0, 0, 0, b'a', b'b'] {
            buffer.push(byte);
            assert_eq!(take_frame(&mut buffer).unwrap(), None);
        }
        buffer.extend_from_slice(b"c\0\0\0\0\x01");
        assert_eq!(take_frame(&mut buffer).unwrap().unwrap(), b"abc");
        assert_eq!(take_frame(&mut buffer).unwrap().unwrap(), b"");
        assert_eq!(take_frame(&mut buffer).unwrap(), None);
        assert_eq!(buffer, [1]);
    }

    #[test]
    fn rejects_a_frame_that_is_too_large() {
        let limit = u32::try_from(MAX_MESSAGE_BYTES).unwrap();
        let mut buffer = limit.to_le_bytes().to_vec();
        assert_eq!(take_frame(&mut buffer).unwrap(), None);
        for length in [limit + 1, u32::MAX] {
            let mut buffer = length.to_le_bytes().to_vec();
            let error = take_frame(&mut buffer).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
    }

    /// On Windows, the address contains only the identity of the user. Thus, one test uses it.
    #[tokio::test]
    async fn the_daemon_and_a_client_exchange_frames() {
        let root = tempfile::tempdir().unwrap();
        let address = Address::of_user(|_| Some(root.path().into())).unwrap();
        assert!(Connection::connect(&address).await.is_err());

        let listener = Listener::bind(&address).unwrap();
        let second = Listener::bind(&address).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);

        let large = vec![7; MAX_MESSAGE_BYTES];
        let client = async {
            let mut client = Connection::connect(&address).await.unwrap();
            client.sender.send(&large).await.unwrap();
            assert_eq!(client.receiver.receive().await.unwrap().unwrap(), b"answer");
            let error = client.sender.send(&vec![0; MAX_MESSAGE_BYTES + 1]).await;
            assert_eq!(error.unwrap_err().kind(), io::ErrorKind::InvalidInput);
        };
        let daemon = async {
            let mut daemon = listener.accept().await.unwrap();
            assert_eq!(daemon.receiver.receive().await.unwrap().unwrap(), large);
            daemon.sender.send(b"answer").await.unwrap();
            assert_eq!(daemon.receiver.receive().await.unwrap(), None);
        };
        tokio::join!(client, daemon);
        drop(listener);

        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;

            // A daemon that failed leaves its socket. The next daemon must start.
            let old = std::os::unix::net::UnixListener::bind(address.as_path()).unwrap();
            drop(old);
            assert!(address.as_path().exists());
            let _listener = Listener::bind(&address).unwrap();
            let mode = std::fs::metadata(address.as_path()).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o600);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_address_needs_an_absolute_directory() {
        for value in [None, Some("relative"), Some("")] {
            assert!(Address::of_user(|_| value.map(OsString::from)).is_err());
        }
        let address = Address::of_user(|_| Some("/run/user/1".into())).unwrap();
        assert_eq!(address.as_path(), Path::new("/run/user/1/gsm/daemon.sock"));
    }
}
