//! The end of the Windows session: the user signs out, or the computer stops.
//!
//! Windows tells this only to a program with a window. A message-only window does not get the message.
//! After the message, Windows waits for approximately 5 seconds, because the window is not visible.
//! The Restart Manager of the Windows Installer sends the same message before it replaces the program.

use std::{io, ptr, sync::OnceLock, sync::mpsc, thread};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::SetProcessShutdownParameters},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
            WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
        },
    },
    core::w,
};

use super::successful;

/// The first position of the range for normal programs. Windows ends the programs with a higher number first.
/// Thus, the game servers still operate when this program gets the message.
const FIRST: u32 = 0x3ff;

/// The function that starts the stop of this program.
static STOP: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Calls `stop` when the session of the user ends. Windows then waits until this program ends.
///
/// `stop` must return immediately. The program must end by itself after its work.
///
/// # Errors
///
/// Returns the error of the operating system. A program can call this function only one time.
pub fn on_end_of_session(stop: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    STOP.set(Box::new(stop))
        .map_err(|_| io::ErrorKind::AlreadyExists)?;
    // SAFETY: this function has no conditions. It changes only a number of this process.
    successful(unsafe { SetProcessShutdownParameters(FIRST, 0) })?;
    // A window belongs to the thread that made it, and only this thread gets its messages.
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("session".to_owned())
        .spawn(move || {
            let window = hidden_window();
            let is_open = window.is_ok();
            // The function that waits for this message ends only after it.
            let _ = sender.send(window.map(drop));
            if is_open {
                receive_messages();
            }
        })?;
    receiver.recv().map_err(io::Error::other)?
}

/// Makes a window that the user does not see. It exists until the end of its thread.
fn hidden_window() -> io::Result<HWND> {
    // SAFETY: a null name is permitted. The result is this program, and it needs no release.
    let module = unsafe { GetModuleHandleW(ptr::null()) };
    let name = w!("gsm-session");
    let class = WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: module,
        lpszClassName: name,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` exists during the call. Its name is a constant, and its function has the correct type.
    if unsafe { RegisterClassW(&raw const class) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the two names are constants. The other pointers are null, and this is permitted.
    let window = unsafe {
        CreateWindowExW(
            0,
            name,
            name,
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            module,
            ptr::null(),
        )
    };
    if window.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(window)
    }
}

fn receive_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` has the type that this function writes. A null window selects all windows of this thread.
    while unsafe { GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: `GetMessageW` wrote a complete message.
        unsafe { DispatchMessageW(&raw const message) };
    }
}

/// Windows calls this function for each message to the window.
///
/// A panic in this function stops the program, because Rust does not permit an unwind through Windows functions.
unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    first: WPARAM,
    second: LPARAM,
) -> LRESULT {
    match message {
        // The other programs or the user can still prevent the end of the session. Thus, do not stop at this time.
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION if first != 0 => {
            if let Some(stop) = STOP.get() {
                stop();
            }
            // Windows ends this program after the return from this function. The game servers need the time.
            loop {
                thread::park();
            }
        }
        // SAFETY: Windows supplied these values for this window.
        _ => unsafe { DefWindowProcW(window, message, first, second) },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SMTO_NORMAL, SendMessageTimeoutW, SendNotifyMessageW,
    };

    use super::*;

    /// All tests are in one function, because a process has only one such window.
    #[test]
    fn the_end_of_the_session_stops_the_program() {
        let (sender, receiver) = mpsc::channel();
        on_end_of_session(move || sender.send(()).unwrap()).unwrap();
        let error = on_end_of_session(|| ()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);

        // SAFETY: the name is a constant, and a null title is permitted.
        let window = unsafe { FindWindowW(w!("gsm-session"), ptr::null()) };
        assert!(!window.is_null());
        let mut answer = 0;
        // SAFETY: Windows examines the window. `answer` is a place for one number.
        let result = unsafe {
            SendMessageTimeoutW(
                window,
                WM_QUERYENDSESSION,
                0,
                0,
                SMTO_NORMAL,
                5000,
                &raw mut answer,
            )
        };
        assert_ne!(result, 0);
        assert_eq!(answer, 1);
        let end_session = |is_real: bool| {
            // SAFETY: Windows examines the window. This message contains no pointer.
            unsafe { SendNotifyMessageW(window, WM_ENDSESSION, is_real.into(), 0) }
        };
        let second = Duration::from_secs(1);
        // The user prevented the end of the session.
        assert_ne!(end_session(false), 0);
        assert!(receiver.recv_timeout(second).is_err());
        assert_ne!(end_session(true), 0);
        receiver.recv_timeout(5 * second).unwrap();
    }
}
