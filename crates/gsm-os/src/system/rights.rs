//! The rights of files, directories, and pipes.

use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsHandle, AsRawHandle},
    path::Path,
    ptr,
};

use windows_sys::Win32::Security::{
    Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW,
        GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SetNamedSecurityInfoW,
    },
    DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorSacl,
    LABEL_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION,
};

use super::{LocalMemory, Sid, no_error, successful, wide};

/// Rights in the form that the Windows functions read (a security descriptor).
pub(super) type Descriptor = LocalMemory<c_void>;

/// Changes the text of rights into its binary form.
pub(super) fn binary(rights: &str) -> io::Result<Descriptor> {
    let text = wide(rights)?;
    let mut descriptor = LocalMemory::empty();
    // SAFETY: the text ends with zero. The function writes a new pointer into `descriptor`. The size is optional.
    successful(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor.0,
            ptr::null_mut(),
        )
    })?;
    Ok(descriptor)
}

/// Changes these parts of binary rights into text.
pub(super) fn text(rights: &Descriptor, parts: OBJECT_SECURITY_INFORMATION) -> io::Result<String> {
    let mut text = LocalMemory::empty();
    // SAFETY: a Windows function made `rights`, or its pointer is null and this function returns an error.
    // The function writes a new pointer into `text`. The length is optional.
    successful(unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            rights.0,
            SDDL_REVISION_1,
            parts,
            &raw mut text.0,
            ptr::null_mut(),
        )
    })?;
    text.text()
}

/// Replaces the rights of a file or a directory. The new files in a directory get the same rights.
///
/// Do not use it for a directory that a game server can change. It could contain a link to a different directory.
pub(crate) fn replace(path: &Path, rights: &str) -> io::Result<()> {
    let path = wide(path)?;
    let descriptor = binary(rights)?;
    let (mut has_entries, mut has_label, mut default) = (0, 0, 0);
    let (mut entries, mut label) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: `descriptor` is valid, and the other pointers are places for the results.
    successful(unsafe {
        GetSecurityDescriptorDacl(
            descriptor.0,
            &raw mut has_entries,
            &raw mut entries,
            &raw mut default,
        )
    })?;
    // SAFETY: `descriptor` is valid, and the other pointers are places for the results.
    successful(unsafe {
        GetSecurityDescriptorSacl(
            descriptor.0,
            &raw mut has_label,
            &raw mut label,
            &raw mut default,
        )
    })?;
    // Without a list of entries, Windows gives all rights to all users.
    if has_entries == 0 || entries.is_null() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut parts = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    if has_label != 0 {
        parts |= LABEL_SECURITY_INFORMATION;
    }
    // SAFETY: the path ends with zero. `entries` and `label` point into `descriptor`, which exists during the call.
    // The owner and the group do not change, so their pointers can be null.
    no_error(unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            parts,
            ptr::null_mut(),
            ptr::null_mut(),
            entries,
            label,
        )
    })
}

/// Reads the rights of a file or a directory as text.
pub(crate) fn read(path: &Path) -> io::Result<String> {
    let path = wide(path)?;
    let mut descriptor = LocalMemory::empty();
    // SAFETY: the path ends with zero. The function writes a new pointer into `descriptor`.
    // The other results are optional.
    no_error(unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut descriptor.0,
        )
    })?;
    text(&descriptor, DACL_SECURITY_INFORMATION)
}

/// Makes sure that this user is the owner of a pipe. A different user cannot make such a pipe.
pub(crate) fn require_owner(pipe: &impl AsHandle, user: &Sid) -> io::Result<()> {
    let mut owner = ptr::null_mut();
    let mut descriptor = LocalMemory::empty();
    // SAFETY: the pipe is open. The function writes a new pointer into `descriptor`, and `owner` points into it.
    // The other results are optional.
    no_error(unsafe {
        GetSecurityInfo(
            pipe.as_handle().as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut descriptor.0,
        )
    })?;
    // SAFETY: Windows wrote the identity into `descriptor`, which exists during this call.
    if unsafe { Sid::from_binary(owner) }? == *user {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "a different user owns the address of the daemon",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::formats;

    #[test]
    fn the_files_in_a_directory_get_its_rights() {
        let root = tempfile::tempdir().unwrap();
        let user = Sid::of_user().unwrap().to_string();
        // The identity of a container that does not exist.
        let server = "S-1-15-2-1-2-3-4-5-6-7";
        replace(root.path(), &formats::server_directory(&user, server)).unwrap();
        fs::create_dir(root.path().join("world")).unwrap();
        fs::write(root.path().join("world/level.dat"), "x").unwrap();
        for path in ["", "world", "world/level.dat"] {
            let rights = read(&root.path().join(path)).unwrap();
            assert!(formats::permits(&rights, server), "{path}: {rights}");
            assert!(!formats::permits_all_apps(&rights), "{path}: {rights}");
        }
    }

    #[test]
    fn rejects_rights_without_a_list_of_entries() {
        let root = tempfile::tempdir().unwrap();
        let before = read(root.path()).unwrap();
        for rights in ["", "x", "O:SY", "S:(ML;;NW;;;LW)"] {
            assert!(replace(root.path(), rights).is_err(), "{rights}");
        }
        assert_eq!(read(root.path()).unwrap(), before);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        let error = read(&root.path().join("missing")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
