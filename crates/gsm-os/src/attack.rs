//! Attacks that need Windows functions. Only the program `gsm-isolation-test` uses them.

use std::{
    io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    ptr,
};

use windows_sys::Win32::System::{
    DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
    Threading::{OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_TERMINATE, PROCESS_VM_READ},
};

/// The clipboard format for text (`CF_UNICODETEXT`).
const TEXT: u32 = 13;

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

/// Tries to read a text from the clipboard.
///
/// # Errors
///
/// Returns the error of Windows if it refuses the access, or if the clipboard contains no text.
pub fn read_clipboard() -> io::Result<()> {
    // SAFETY: a null window is permitted. The clipboard then belongs to this thread.
    if unsafe { OpenClipboard(ptr::null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this thread opened the clipboard. The test does not use the memory of the result.
    let text = unsafe { GetClipboardData(TEXT) };
    let result = if text.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    };
    // SAFETY: this thread opened the clipboard.
    unsafe { CloseClipboard() };
    result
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
}
