//! Texts in the Windows registry.

use std::{ffi::OsString, io, os::windows::ffi::OsStringExt, ptr};

use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
};

use super::{no_error, wide};

/// The maximum number of characters. It is the maximum length of a path in Windows.
const MAX_CHARACTERS: usize = 32_768;

/// Reads a text from the Windows registry of the user, for example the directory of an installed program.
///
/// A key or a value that does not exist gives `None`. Each program of the user can change these values.
///
/// # Errors
///
/// Returns the error of the operating system, for example if the value is not a text.
pub fn registry_text_of_user(key: &str, name: &str) -> io::Result<Option<OsString>> {
    let (key, name) = (wide(key)?, wide(name)?);
    let mut buffer = vec![0_u16; MAX_CHARACTERS];
    let mut bytes = u32::try_from(size_of_val(buffer.as_slice())).map_err(io::Error::other)?;
    // SAFETY: the two texts end with zero, and `buffer` has space for this number of bytes.
    // The function accepts a null pointer for the type of the value.
    let error = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut bytes,
        )
    };
    if error == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    no_error(error)?;
    // The function writes a zero at the end of the text.
    let length = buffer.iter().position(|character| *character == 0);
    buffer.truncate(length.unwrap_or(buffer.len()));
    Ok(Some(OsString::from_wide(&buffer)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_text_of_the_user() {
        // Windows makes this value for each user, for example `en-US`.
        let locale = registry_text_of_user(r"Control Panel\International", "LocaleName");
        assert!(locale.unwrap().unwrap().len() >= 2);
    }

    #[test]
    fn an_absent_value_is_not_an_error() {
        for (key, name) in [("Environment", "gsm-absent"), (r"Software\gsm-absent", "a")] {
            assert_eq!(registry_text_of_user(key, name).unwrap(), None);
        }
        assert!(registry_text_of_user("a\0b", "a").is_err());
    }
}
