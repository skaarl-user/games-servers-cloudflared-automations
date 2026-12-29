//! The group of all processes of one game server.

use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
};

use gsm_core::config::MemoryMib;
use windows_sys::Win32::{
    Foundation::DuplicateHandle,
    Storage::FileSystem::SYNCHRONIZE,
    System::{
        JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
            JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS,
            JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS,
            JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
            JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
            JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_BASIC_UI_RESTRICTIONS,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
            JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
        },
        Threading::GetCurrentProcess,
    },
};

use super::successful;

const BYTES_PER_MIB: usize = 1024 * 1024;
/// The exit code of a game server that the software stops by force.
const STOPPED: u32 = 1;

/// The limits for the clipboard, the windows, and the settings of the user. A game server needs none of them.
///
/// These limits also apply if the game server finds a way to the desktop of the user.
const DESKTOP_LIMITS: u32 = JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_EXITWINDOWS
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_READCLIPBOARD
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD;

/// A job object. Windows stops all its processes when no program has an open handle to it.
#[derive(Debug)]
pub(crate) struct Job(OwnedHandle);

impl Job {
    /// Makes a job that limits the memory of all its processes together. They also cannot use the desktop of the user.
    pub(crate) fn new(memory: MemoryMib) -> io::Result<Self> {
        // SAFETY: the two pointers can be null. The job then has the default rights and no name.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the function above made this handle, and only this value closes it.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_JOB_MEMORY
                    // Without this limit, a failure can open a window that nobody sees. The process then never ends.
                    | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
                ..Default::default()
            },
            JobMemoryLimit: usize::try_from(memory.get())
                .ok()
                .and_then(|mib| mib.checked_mul(BYTES_PER_MIB))
                .ok_or(io::ErrorKind::InvalidInput)?,
            ..Default::default()
        };
        let size = u32::try_from(size_of_val(&limits)).map_err(io::Error::other)?;
        // SAFETY: the job is open. `limits` has the type of this information class, and `size` is its size.
        successful(unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size,
            )
        })?;
        let limits = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: DESKTOP_LIMITS,
        };
        let size = u32::try_from(size_of_val(&limits)).map_err(io::Error::other)?;
        // SAFETY: the job is open. `limits` has the type of this information class, and `size` is its size.
        successful(unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectBasicUIRestrictions,
                (&raw const limits).cast(),
                size,
            )
        })?;
        Ok(job)
    }

    /// Stops all processes in the job immediately.
    pub(crate) fn stop(&self) -> io::Result<()> {
        // SAFETY: the job is open.
        successful(unsafe { TerminateJobObject(self.0.as_raw_handle(), STOPPED) })
    }

    pub(super) fn handle(&self) -> &OwnedHandle {
        &self.0
    }

    /// A second handle for the launcher. While it is open, the job continues without the daemon.
    ///
    /// Thus, the launcher can save the world if the daemon fails. This handle cannot change the limits.
    pub(super) fn handle_without_rights(&self) -> io::Result<OwnedHandle> {
        // SAFETY: this function has no conditions. Its result needs no release.
        let process = unsafe { GetCurrentProcess() };
        let mut handle = ptr::null_mut();
        // SAFETY: the job and the process are valid, and `handle` is a place for one handle.
        successful(unsafe {
            DuplicateHandle(
                process,
                self.0.as_raw_handle(),
                process,
                &raw mut handle,
                SYNCHRONIZE,
                0,
                0,
            )
        })?;
        // SAFETY: the function above made this handle, and only this value closes it.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_handle_cannot_change_the_job() {
        let job = Job::new(MemoryMib::try_from(512).unwrap()).unwrap();
        let second = Job(job.handle_without_rights().unwrap());
        assert_eq!(
            second.stop().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        job.stop().unwrap();
    }
}
