//! A private connection between two programs on this computer.
//!
//! It is a Unix socket on Linux and a named pipe on Windows.
//! The local protocol and the relay use it.

use std::{io, path::Path};

use interprocess::local_socket::{
    GenericFilePath, ListenerOptions, ToFsName,
    tokio::{Listener, Stream, prelude::*},
};

/// The identity of a game server.
#[cfg(windows)]
pub(crate) type Identity = crate::system::Sid;
/// Linux needs no identity, because the isolation shows only the correct socket to each game server.
#[cfg(target_os = "linux")]
pub(crate) type Identity = std::convert::Infallible;

/// Starts to listen. It is an error if a different program already uses the name.
///
/// Only the programs of this user can connect. On Windows, `server` also permits one game server.
pub(crate) fn listen(name: &Path, server: Option<&Identity>) -> io::Result<Listener> {
    let options = ListenerOptions::new().name(name.to_fs_name::<GenericFilePath>()?);
    protect(options, server)?.create_tokio()
}

#[cfg(target_os = "linux")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same function on Windows can fail"
)]
fn protect<'a>(
    options: ListenerOptions<'a>,
    _: Option<&Identity>,
) -> io::Result<ListenerOptions<'a>> {
    use interprocess::os::unix::local_socket::ListenerOptionsExt;

    Ok(options.mode(0o600))
}

/// The default rights of a pipe let all users read it. Thus, the software sets its own rights.
#[cfg(windows)]
fn protect<'a>(
    options: ListenerOptions<'a>,
    server: Option<&Identity>,
) -> io::Result<ListenerOptions<'a>> {
    use interprocess::os::windows::{
        ToWtf16, local_socket::ListenerOptionsExt, security_descriptor::SecurityDescriptor,
    };

    let user = crate::system::Sid::of_user()?.to_string();
    let server = server.map(ToString::to_string);
    let rights = crate::formats::pipe(&user, server.as_deref());
    let rights = rights.as_str().to_wtf_16().map_err(io::Error::other)?;
    Ok(options.security_descriptor(SecurityDescriptor::deserialize(&rights)?))
}

/// Connects to a program that listens.
pub(crate) async fn connect(name: &Path) -> io::Result<Stream> {
    Stream::connect(name.to_fs_name::<GenericFilePath>()?).await
}
