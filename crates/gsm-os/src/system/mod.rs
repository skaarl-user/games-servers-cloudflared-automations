//! The Windows functions. This module contains all `unsafe` code of the product (ADR 0010).
//!
//! - Each `unsafe` block contains one call and its safety reason.
//! - The other modules get only safe functions, which own each handle and each memory area.
//! - The tests are in this module, and in the program `gsm-isolation-test` for the parts that need the isolation.

pub(crate) mod desktop;
mod drive;
mod final_path;
mod identity;
mod job;
mod program;
mod registry;
pub(crate) mod rights;
mod session;

use std::{
    ffi::OsStr, fs::File, io, os::windows::ffi::OsStrExt, os::windows::io::AsRawHandle, ptr,
};

use windows_sys::{
    Win32::{
        Foundation::{LocalFree, WIN32_ERROR},
        Globalization::lstrlenW,
        Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
    },
    core::BOOL,
};

pub(crate) use desktop::Desktop;
pub(crate) use drive::VirtualDrive;
pub use final_path::final_path;
pub(crate) use identity::{Sid, remove_container};
pub(crate) use job::Job;
pub(crate) use program::{Isolated, Kind, Process, Program};
pub use registry::registry_text_of_user;
pub use session::on_end_of_session;

/// The number of names (hard links) of a file.
pub(crate) fn number_of_names(file: &File) -> io::Result<u32> {
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` is open during the call, and `information` has the type that this function writes.
    successful(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut information) })?;
    Ok(information.nNumberOfLinks)
}

/// The result of a function that shows a failure with zero.
///
/// Call it immediately after the function. A different function can replace the error.
fn successful(result: BOOL) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The result of a function that returns the number of its error.
fn no_error(error: WIN32_ERROR) -> io::Result<()> {
    if error == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(error.cast_signed()))
    }
}

/// A text for Windows: UTF-16 with a zero at the end.
fn wide(text: impl AsRef<OsStr>) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.as_ref().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

/// Memory that a Windows function made with `LocalAlloc`. Rust releases it at the end.
#[derive(Debug)]
struct LocalMemory<T>(*mut T);

impl<T> LocalMemory<T> {
    /// Memory for a function that writes the pointer.
    fn empty() -> Self {
        Self(ptr::null_mut())
    }
}

impl<T> Drop for LocalMemory<T> {
    fn drop(&mut self) {
        // SAFETY: the pointer is null or it comes from `LocalAlloc`, and only this value releases it.
        // The function ignores a null pointer.
        unsafe { LocalFree(self.0.cast()) };
    }
}

impl LocalMemory<u16> {
    /// Copies a text that ends with zero.
    fn text(&self) -> io::Result<String> {
        if self.0.is_null() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // SAFETY: the pointer is not null. The function that made this memory wrote a zero at the end of the text.
        let length = unsafe { lstrlenW(self.0) };
        let length = usize::try_from(length).map_err(io::Error::other)?;
        // SAFETY: `lstrlenW` found this number of characters in the memory. It stays valid while `self` exists.
        let text = unsafe { std::slice::from_raw_parts(self.0, length) };
        String::from_utf16(text).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn counts_the_names_of_a_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a");
        fs::write(&path, "").unwrap();
        assert_eq!(number_of_names(&File::open(&path).unwrap()).unwrap(), 1);
        fs::hard_link(&path, root.path().join("b")).unwrap();
        assert_eq!(number_of_names(&File::open(&path).unwrap()).unwrap(), 2);
    }

    #[test]
    fn a_text_ends_with_one_zero() {
        assert_eq!(wide("aé").unwrap(), [0x61, 0xe9, 0]);
        assert!(wide("a\0b").is_err());
    }

    #[test]
    fn an_empty_memory_is_an_error() {
        assert!(LocalMemory::<u16>::empty().text().is_err());
    }
}
