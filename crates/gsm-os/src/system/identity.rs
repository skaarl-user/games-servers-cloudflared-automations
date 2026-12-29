//! The identities of the user and of the game servers.

use std::{
    fmt, io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
};

use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND},
        Security::{
            Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW},
            FreeSid, GetTokenInformation,
            Isolation::{
                CreateAppContainerProfile, DeleteAppContainerProfile,
                DeriveAppContainerSidFromAppContainerName,
            },
            PSID, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::HRESULT,
};

use super::{LocalMemory, no_error, successful, wide};

/// The identity of a user or of a game server, for example `S-1-15-2-…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sid(String);

impl fmt::Display for Sid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The result of [`GetTokenInformation`]. Windows writes the identity after the structure.
#[repr(C)]
struct User {
    user: TOKEN_USER,
    identity: [u8; SECURITY_MAX_SID_SIZE as usize],
}

impl Sid {
    /// The identity of the user who started this program.
    pub(crate) fn of_user() -> io::Result<Self> {
        // SAFETY: this function has no conditions. Its result needs no release.
        let process = unsafe { GetCurrentProcess() };
        let mut token = ptr::null_mut();
        // SAFETY: `process` is valid, and `token` is a place for one handle.
        successful(unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) })?;
        // SAFETY: the function above opened this handle, and only this value closes it.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut user = User {
            user: TOKEN_USER::default(),
            identity: [0; SECURITY_MAX_SID_SIZE as usize],
        };
        let size = u32::try_from(size_of::<User>()).map_err(io::Error::other)?;
        let mut length = 0;
        // SAFETY: `user` has the alignment of `TOKEN_USER` and the size `size`. It has space for the longest identity.
        successful(unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                (&raw mut user).cast(),
                size,
                &raw mut length,
            )
        })?;
        // SAFETY: Windows wrote the identity into `user`, which exists during this call.
        unsafe { Self::from_binary(user.user.User.Sid) }
    }

    /// The identity of a game server. The same name always gives the same identity.
    ///
    /// Windows also makes a small directory for the temporary files of this identity.
    /// It stays until [`remove_container`].
    pub(crate) fn of_container(name: &str) -> io::Result<Self> {
        let name = wide(name)?;
        let mut sid = ContainerSid(ptr::null_mut());
        // SAFETY: the three texts end with zero. The list of the capabilities is empty, so its pointer can be null.
        // `sid` is a place for one pointer.
        let mut result = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                ptr::null(),
                0,
                &raw mut sid.0,
            )
        };
        if error_number(result) == Some(ERROR_ALREADY_EXISTS) {
            // SAFETY: the text ends with zero, and `sid` is a place for one pointer. It is empty after the failure.
            result =
                unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &raw mut sid.0) };
        }
        no_failure(result)?;
        // SAFETY: Windows made this identity, and `sid` releases it after this call.
        unsafe { Self::from_binary(sid.0) }
    }

    /// The identity of a container that does not exist.
    #[cfg(test)]
    pub(super) fn of_test() -> Self {
        Self("S-1-15-2-1-2-3-4-5-6-7".to_owned())
    }

    /// Changes a binary identity into text.
    ///
    /// # Safety
    ///
    /// `sid` must be null, or it must point to an identity that Windows wrote and that exists during this call.
    pub(super) unsafe fn from_binary(sid: PSID) -> io::Result<Self> {
        let mut text = LocalMemory::empty();
        // SAFETY: the caller makes sure that the identity exists. The function returns an error if the pointer is null.
        // It writes a new pointer into `text`.
        successful(unsafe { ConvertSidToStringSidW(sid, &raw mut text.0) })?;
        text.text().map(Self)
    }

    /// Changes the text into a binary identity. It is valid while the result exists.
    pub(super) fn to_binary(&self) -> io::Result<BinarySid> {
        binary(&self.0)
    }
}

/// An identity in the form that the Windows functions read.
pub(super) type BinarySid = LocalMemory<std::ffi::c_void>;

/// Changes the text of an identity into its binary form.
pub(super) fn binary(sid: &str) -> io::Result<BinarySid> {
    let text = wide(sid)?;
    let mut binary = LocalMemory::empty();
    // SAFETY: the text ends with zero, and the function writes a new pointer into `binary`.
    successful(unsafe { ConvertStringSidToSidW(text.as_ptr(), &raw mut binary.0) })?;
    Ok(binary)
}

/// Deletes all data that Windows keeps for the identity of a game server.
pub(crate) fn remove_container(name: &str) -> io::Result<()> {
    let name = wide(name)?;
    // SAFETY: the text ends with zero.
    let result = unsafe { DeleteAppContainerProfile(name.as_ptr()) };
    if error_number(result) == Some(ERROR_FILE_NOT_FOUND) {
        return Ok(());
    }
    no_failure(result)
}

/// An identity from the functions for containers. It needs a different release function.
struct ContainerSid(PSID);

impl Drop for ContainerSid {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the functions for containers made this identity, and only this value releases it.
            unsafe { FreeSid(self.0) };
        }
    }
}

/// The number of a Windows error in a result of type `HRESULT`.
fn error_number(result: HRESULT) -> Option<u32> {
    /// The upper half of a result that contains the number of a Windows error.
    const WINDOWS_ERROR: u32 = 0x8007_0000;

    let result = result.cast_unsigned();
    (result & 0xffff_0000 == WINDOWS_ERROR).then_some(result & 0xffff)
}

fn no_failure(result: HRESULT) -> io::Result<()> {
    match error_number(result) {
        Some(error) => no_error(error),
        None if result < 0 => Err(io::Error::from_raw_os_error(result)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_user() {
        let user = Sid::of_user().unwrap();
        assert!(user.to_string().starts_with("S-1-5-"), "{user}");
        assert_eq!(user, Sid::of_user().unwrap());
        let binary = user.to_binary().unwrap();
        // SAFETY: Windows made this identity, and `binary` releases it after this call.
        assert_eq!(unsafe { Sid::from_binary(binary.0) }.unwrap(), user);
        // SAFETY: a null pointer is permitted.
        assert!(unsafe { Sid::from_binary(ptr::null_mut()) }.is_err());
    }

    #[test]
    fn rejects_an_incorrect_identity() {
        for text in ["user", "S-1-", "S-1-5-21\0"] {
            assert!(binary(text).is_err(), "{text}");
        }
    }

    #[test]
    fn reads_the_results_of_the_container_functions() {
        assert!(no_failure(0).is_ok());
        let result = |number: u32| no_failure(number.cast_signed()).unwrap_err();
        assert_eq!(result(0x8007_0005).kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            result(0x8000_4001).raw_os_error(),
            Some(0x8000_4001_u32.cast_signed())
        );
        assert_eq!(
            error_number(0x8007_00b7_u32.cast_signed()),
            Some(ERROR_ALREADY_EXISTS)
        );
    }
}
