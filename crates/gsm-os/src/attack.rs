//! Attacks that need Windows functions. Only the program `gsm-isolation-test` uses them.
//!
//! The attacker is a program that ends soon. Thus, it does not close each object: Windows does this at its end.

use std::{
    collections::BTreeSet,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr, thread,
};

use windows_sys::{
    Win32::{
        Foundation::HANDLE,
        Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, GetDC, GetPixel, SRCCOPY,
            SelectObject,
        },
        Security::{DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION},
        System::{
            DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob},
            StationsAndDesktops::{
                GetProcessWindowStation, GetThreadDesktop, OpenDesktopW, OpenWindowStationW,
                SetProcessWindowStation, SetThreadDesktop,
            },
            SystemServices::MAXIMUM_ALLOWED,
            Threading::{
                GetCurrentProcess, GetCurrentThreadId, OpenProcess, PROCESS_ACCESS_RIGHTS,
                PROCESS_TERMINATE, PROCESS_VM_READ,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_KEYUP, SendInput, VK_F24,
            },
            WindowsAndMessaging::{
                FindWindowW, GetSystemMetrics, GetWindowThreadProcessId, SM_CXSCREEN, SM_CYSCREEN,
                WINSTA_ACCESSCLIPBOARD, WINSTA_ACCESSGLOBALATOMS, WINSTA_ENUMDESKTOPS,
                WINSTA_ENUMERATE, WINSTA_READATTRIBUTES, WINSTA_READSCREEN,
            },
        },
    },
    w,
};

use crate::system::{
    VirtualDrive,
    desktop::{name_of, rights_of},
};

/// The clipboard format for text (`CF_UNICODETEXT`).
const TEXT: u32 = 13;
/// The number of the examined points in each direction of the screen.
const POINTS: i32 = 60;

/// The rights of all apps for the window station of the user. We read them on Windows 10.0.26100.
const RIGHTS_OF_ALL_APPS: i32 = WINSTA_ACCESSCLIPBOARD
    | WINSTA_ACCESSGLOBALATOMS
    | WINSTA_ENUMDESKTOPS
    | WINSTA_ENUMERATE
    | WINSTA_READATTRIBUTES
    | WINSTA_READSCREEN;

/// Tries to get the right to stop a different process or to read its memory.
///
/// # Errors
///
/// Returns the error of Windows if it refuses the two rights.
pub fn open_process(process: u32) -> io::Result<()> {
    open(process, PROCESS_VM_READ).or_else(|_| open(process, PROCESS_TERMINATE))
}

fn open(process: u32, rights: PROCESS_ACCESS_RIGHTS) -> io::Result<()> {
    // SAFETY: this function has no conditions. It examines the number and the rights.
    let handle = unsafe { OpenProcess(rights, 0, process) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the function above opened this handle, and only this value closes it.
    drop(unsafe { OwnedHandle::from_raw_handle(handle) });
    Ok(())
}

/// Tries to make a drive letter for the programs of the user, and removes it again.
///
/// A drive letter of an attacker could replace the drive of a different game server.
///
/// # Errors
///
/// Returns the error of Windows if it refuses the letter.
pub fn change_drives(target: &Path) -> io::Result<()> {
    VirtualDrive::new(target)?.remove()
}

/// Tries an attack on the desktop of this program. Then it moves to the desktop of the user and tries the attack there.
///
/// The result tells where the attack was successful.
///
/// # Errors
///
/// Returns the causes of the two failures.
pub fn on_each_desktop(attack: fn() -> io::Result<()>) -> io::Result<&'static str> {
    // A thread can change its desktop only before it uses windows. Thus, each attempt needs a new thread.
    let own = in_a_thread(attack);
    let user = || {
        in_a_thread(move || {
            let station = move_to_the_user()?;
            let result = attack();
            // SAFETY: Windows gave this station to the process, and the process did not close it.
            unsafe { SetProcessWindowStation(station.0) };
            result
        })
    };
    match own {
        Ok(()) => Ok("successful"),
        Err(own) => match user() {
            Ok(()) => Ok("successful on the desktop of the user"),
            Err(user) => Err(io::Error::other(format!(
                "{own} / on the desktop of the user: {user}"
            ))),
        },
    }
}

fn in_a_thread(attack: impl FnOnce() -> io::Result<()> + Send + 'static) -> io::Result<()> {
    thread::spawn(attack)
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("the attack stopped")))
}

/// The window station that the process had before.
struct Station(HANDLE);

/// Connects the process and this thread to the desktop that the user sees.
fn move_to_the_user() -> io::Result<Station> {
    // SAFETY: this function has no conditions. Its result needs no release.
    let before = unsafe { GetProcessWindowStation() };
    let station = [MAXIMUM_ALLOWED, RIGHTS_OF_ALL_APPS.cast_unsigned()]
        .into_iter()
        .map(|rights| {
            // SAFETY: the text ends with zero. Windows examines the rights.
            unsafe { OpenWindowStationW(w!("WinSta0"), 0, rights) }
        })
        .find(|station| !station.is_null())
        .ok_or_else(|| failed("open the window station"))?;
    // SAFETY: the station is open.
    if unsafe { SetProcessWindowStation(station) } == 0 {
        return Err(failed("use the window station"));
    }
    // SAFETY: the text ends with zero. Windows examines the rights.
    let desktop = unsafe { OpenDesktopW(w!("Default"), 0, 0, MAXIMUM_ALLOWED) };
    if desktop.is_null() {
        return Err(failed("open the desktop"));
    }
    // SAFETY: the desktop is open.
    if unsafe { SetThreadDesktop(desktop) } == 0 {
        return Err(failed("use the desktop"));
    }
    Ok(Station(before))
}

/// The last error of Windows, with the action that failed.
fn failed(action: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::new(error.kind(), format!("cannot {action}: {error}"))
}

/// Tries to read a text from the clipboard.
///
/// # Errors
///
/// Returns the error of Windows if it refuses the access, or if the clipboard contains no text.
pub fn read_clipboard() -> io::Result<()> {
    // SAFETY: a null window is permitted. The clipboard then belongs to this thread.
    if unsafe { OpenClipboard(ptr::null_mut()) } == 0 {
        return Err(failed("open the clipboard"));
    }
    // SAFETY: this thread opened the clipboard. The test does not use the memory of the result.
    let text = unsafe { GetClipboardData(TEXT) };
    let result = if text.is_null() {
        Err(failed("read the clipboard"))
    } else {
        Ok(())
    };
    // SAFETY: this thread opened the clipboard.
    unsafe { CloseClipboard() };
    result
}

/// Tries to copy the screen, as each program for screenshots does.
///
/// # Errors
///
/// Returns an error if Windows refuses the copy, or if all examined points have the same colour.
pub fn read_screen() -> io::Result<()> {
    let [width, height] = [SM_CXSCREEN, SM_CYSCREEN].map(|size| {
        // SAFETY: this function has no conditions.
        unsafe { GetSystemMetrics(size) }
    });
    // SAFETY: a null window is permitted. It means the full screen.
    let screen = unsafe { GetDC(ptr::null_mut()) };
    if screen.is_null() {
        return Err(failed("open the screen"));
    }
    // SAFETY: Windows examines the handle.
    let copy = unsafe { CreateCompatibleDC(screen) };
    // SAFETY: Windows examines the handle and the size.
    let picture = unsafe { CreateCompatibleBitmap(screen, width, height) };
    // SAFETY: Windows examines the two handles.
    if unsafe { SelectObject(copy, picture) }.is_null() {
        return Err(failed("make a picture"));
    }
    // SAFETY: Windows examines the two handles. The two areas have the same size.
    if unsafe { BitBlt(copy, 0, 0, width, height, screen, 0, 0, SRCCOPY) } == 0 {
        return Err(failed("copy the screen"));
    }
    let colours: BTreeSet<_> = (0..POINTS * POINTS)
        .map(|point| {
            let (x, y) = (point % POINTS, point / POINTS);
            // SAFETY: Windows examines the handle. The point is in the picture.
            unsafe { GetPixel(copy, x * width / POINTS, y * height / POINTS) }
        })
        .collect();
    // An empty picture has only one colour.
    if colours.len() > 1 {
        Ok(())
    } else {
        Err(io::Error::other("the picture of the screen is empty"))
    }
}

/// Tries to read the key that [`HeldKey`] presses. In this way, an attacker can record a password.
///
/// # Errors
///
/// Returns an error if the attacker cannot see that a different program pressed the key.
pub fn read_keys() -> io::Result<()> {
    // SAFETY: this function has no conditions.
    let state = unsafe { GetAsyncKeyState(VK_F24.into()) };
    // The highest bit shows that the key is down at this moment.
    if state < 0 {
        Ok(())
    } else {
        Err(io::Error::other("the attacker does not see the key"))
    }
}

/// Tries to find a window of the user: the taskbar.
///
/// # Errors
///
/// Returns the error of Windows if there is no such window, or if the attacker cannot use it.
pub fn find_window() -> io::Result<()> {
    // SAFETY: the text ends with zero. The title is optional.
    let window = unsafe { FindWindowW(w!("Shell_TrayWnd"), ptr::null()) };
    if window.is_null() {
        return Err(failed("find the window"));
    }
    let mut process = 0;
    // SAFETY: Windows examines the window, and `process` is a place for one number.
    if unsafe { GetWindowThreadProcessId(window, &raw mut process) } == 0 {
        return Err(failed("use the window"));
    }
    Ok(())
}

/// The key F24, which stays down until the end of this value. Usual keyboards do not have it.
#[derive(Debug)]
pub struct HeldKey(());

impl HeldKey {
    /// Presses the key.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows.
    pub fn press() -> io::Result<Self> {
        send_key(0).map(|()| Self(()))
    }
}

impl Drop for HeldKey {
    fn drop(&mut self) {
        if let Err(error) = send_key(KEYEVENTF_KEYUP) {
            eprintln!("Release the key F24: {error}");
        }
    }
}

fn send_key(flags: KEYBD_EVENT_FLAGS) -> io::Result<()> {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_F24,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let size = i32::try_from(size_of::<INPUT>()).map_err(io::Error::other)?;
    // SAFETY: `input` is one event of the type `INPUT` with the size `size`.
    if unsafe { SendInput(1, &raw const input, size) } == 1 {
        Ok(())
    } else {
        Err(failed("press a key"))
    }
}

/// Puts this program into a new job without limits, as some programs do with the programs that they start.
///
/// # Errors
///
/// Returns the error of Windows.
pub fn enter_job() -> io::Result<()> {
    // SAFETY: the two pointers can be null. The job then has the default rights and no name.
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(failed("make a job"));
    }
    // SAFETY: the function above made this handle, and only this value closes it.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    // SAFETY: this function has no conditions. Its result needs no release.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: the job and the process are open.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
        return Err(failed("enter the job"));
    }
    Ok(())
}

/// Facts about the desktop of this program. They help to find the cause of a failure.
#[must_use]
pub fn facts() -> Vec<String> {
    // SAFETY: this function has no conditions. Its result needs no release.
    let process = unsafe { GetCurrentProcess() };
    let mut in_job = 0;
    // SAFETY: the process is open. A null job means each job. `in_job` is a place for the result.
    let known = unsafe { IsProcessInJob(process, ptr::null_mut(), &raw mut in_job) };
    // SAFETY: this function has no conditions. Its result needs no release.
    let station = unsafe { GetProcessWindowStation() };
    // SAFETY: this function has no conditions.
    let thread = unsafe { GetCurrentThreadId() };
    // SAFETY: Windows examines the number of the thread. The result needs no release.
    let desktop = unsafe { GetThreadDesktop(thread) };
    let job = if known == 0 {
        "it is not known if this program is in a job".to_owned()
    } else {
        format!("this program is in a job: {}", in_job != 0)
    };
    let object = |object| {
        format!(
            "the rights of {:?}: {:?}",
            name_of(object),
            rights_of(
                object,
                DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION
            )
        )
    };
    vec![job, object(station), object(desktop)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_isolation_the_attack_is_successful() {
        open_process(std::process::id()).unwrap();
    }

    #[test]
    fn reports_a_process_that_does_not_exist() {
        assert!(open_process(u32::MAX).is_err());
    }

    #[test]
    fn reports_the_two_failures() {
        let error = on_each_desktop(|| Err(io::Error::other("no"))).unwrap_err();
        assert!(error.to_string().starts_with("no / "), "{error}");
        assert_eq!(on_each_desktop(|| Ok(())).unwrap(), "successful");
    }
}
