//! The hidden desktop of a game server.
//!
//! A window station has its own clipboard. A desktop has its own windows, and only one desktop gets the keys.
//! The user sees the desktops of the station `WinSta0`. Windows never shows the desktops of a different station.

use std::{
    io, ptr,
    sync::{Mutex, PoisonError},
};

use windows_sys::Win32::{
    Foundation::HANDLE,
    Security::{
        Authorization::{GetSecurityInfo, SE_WINDOW_OBJECT},
        DACL_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
        SetUserObjectSecurity,
    },
    Storage::FileSystem::{READ_CONTROL, WRITE_DAC},
    System::StationsAndDesktops::{
        CloseDesktop, CloseWindowStation, CreateDesktopW, CreateWindowStationW,
        DESKTOP_CREATEWINDOW, GetProcessWindowStation, GetUserObjectInformationW, HDESK, HWINSTA,
        SetProcessWindowStation, UOI_NAME,
    },
    UI::WindowsAndMessaging::{WINSTA_CREATEDESKTOP, WINSTA_READATTRIBUTES},
};

use super::{LocalMemory, Sid, no_error, rights, successful, wide};
use crate::{formats, unique};

/// More characters than the name of a window station can have, for example `Service-0x0-1a2b3c$`.
const NAME_LENGTH: usize = 256;

/// Windows makes a desktop in the current window station of the process. Only one thread can change this station.
static CURRENT_STATION: Mutex<()> = Mutex::new(());

/// A desktop that nobody sees. It exists until the software drops this value and the last program on it ends.
#[derive(Debug)]
pub(crate) struct Desktop {
    name: String,
    /// These two values only keep the objects.
    _handle: OpenDesktop,
    _station: Station,
}

impl Desktop {
    /// Makes a desktop that only the user and this game server can use.
    pub(crate) fn new(user: &Sid, server: &Sid) -> io::Result<Self> {
        let user = user.to_string();
        let station = Station::open(&formats::window_station(&user))?;
        station.permit_all_apps()?;
        let name = format!("gsm-{}", unique::name());
        let rights = formats::desktop(&user, &server.to_string());
        Ok(Self {
            _handle: station.new_desktop(&name, &rights)?,
            name: format!(r"{}\{name}", name_of(station.handle())?),
            _station: station,
        })
    }

    /// The name for the start of a program: the window station and the desktop.
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// A window station. Its handle is a number, and not an address in the memory.
#[derive(Debug)]
struct Station(usize);

impl Station {
    /// Opens the hidden window station of this session. If it does not exist, it gets these rights.
    ///
    /// Only an administrator can select the name of a window station. Without a name, a session has one hidden station.
    /// A different program of the user can also use it, for example a browser for its own isolation.
    fn open(rights: &str) -> io::Result<Self> {
        let rights = rights::binary(rights)?;
        let attributes = attributes(&rights)?;
        let access = WINSTA_CREATEDESKTOP | WINSTA_READATTRIBUTES;
        // SAFETY: a null name is permitted. `attributes` and `rights` exist during the call.
        let station = unsafe {
            CreateWindowStationW(
                ptr::null(),
                0,
                access.cast_unsigned() | READ_CONTROL | WRITE_DAC,
                &raw const attributes,
            )
        };
        if station.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(station.addr()))
    }

    fn handle(&self) -> HWINSTA {
        ptr::without_provenance_mut(self.0)
    }

    /// Adds the right of all apps if a different program made the station without it.
    ///
    /// Without this right, Windows cannot start a program of an `AppContainer` on the station.
    fn permit_all_apps(&self) -> io::Result<()> {
        let rights = rights_of(self.handle(), DACL_SECURITY_INFORMATION)?;
        if formats::permits_all_apps(&rights) {
            return Ok(());
        }
        let rights = rights::binary(&formats::with_all_apps(&rights))?;
        // SAFETY: the station is open, and `rights` exists during the call.
        successful(unsafe {
            SetUserObjectSecurity(self.handle(), &DACL_SECURITY_INFORMATION, rights.0)
        })
    }

    fn new_desktop(&self, name: &str, rights: &str) -> io::Result<OpenDesktop> {
        let name = wide(name)?;
        let rights = rights::binary(rights)?;
        let attributes = attributes(&rights)?;
        let _only_this_thread = CURRENT_STATION
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // SAFETY: this function has no conditions. Its result needs no release.
        let before = unsafe { GetProcessWindowStation() };
        if before.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the station is open.
        successful(unsafe { SetProcessWindowStation(self.handle()) })?;
        // SAFETY: `name` ends with zero, and the two pointers that Windows does not use are null.
        // `attributes` and `rights` exist during the call.
        let desktop = unsafe {
            CreateDesktopW(
                name.as_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                DESKTOP_CREATEWINDOW,
                &raw const attributes,
            )
        };
        let desktop = if desktop.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(OpenDesktop(desktop.addr()))
        };
        // SAFETY: Windows gave this station to the process, and the process did not close it.
        successful(unsafe { SetProcessWindowStation(before) })?;
        desktop
    }
}

impl Drop for Station {
    fn drop(&mut self) {
        // SAFETY: this value opened the station, and only this value closes it.
        unsafe { CloseWindowStation(self.handle()) };
    }
}

/// An open desktop. Its handle is a number, and not an address in the memory.
#[derive(Debug)]
struct OpenDesktop(usize);

impl Drop for OpenDesktop {
    fn drop(&mut self) {
        let desktop: HDESK = ptr::without_provenance_mut(self.0);
        // SAFETY: `new_desktop` opened this desktop, and only this value closes it.
        unsafe { CloseDesktop(desktop) };
    }
}

/// The name of a window station or a desktop.
pub(crate) fn name_of(object: HANDLE) -> io::Result<String> {
    let mut name = [0_u16; NAME_LENGTH];
    let size = u32::try_from(size_of_val(&name)).map_err(io::Error::other)?;
    let mut length = 0;
    // SAFETY: Windows examines the handle. `name` has the size `size`, and `length` is a place for one number.
    successful(unsafe {
        GetUserObjectInformationW(
            object,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            size,
            &raw mut length,
        )
    })?;
    match name.split(|character| *character == 0).next() {
        Some(text) if !text.is_empty() => String::from_utf16(text).map_err(io::Error::other),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// These parts of the rights of a window station or a desktop.
pub(crate) fn rights_of(object: HANDLE, parts: OBJECT_SECURITY_INFORMATION) -> io::Result<String> {
    let mut rights = LocalMemory::empty();
    // SAFETY: Windows examines the handle. The function writes a new pointer into `rights`.
    // The other results are optional.
    no_error(unsafe {
        GetSecurityInfo(
            object,
            SE_WINDOW_OBJECT,
            parts,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut rights.0,
        )
    })?;
    rights::text(&rights, parts)
}

/// The rights of a new object. Other programs do not get the handle. `rights` must exist as long as the result.
fn attributes(rights: &rights::Descriptor) -> io::Result<SECURITY_ATTRIBUTES> {
    Ok(SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
        lpSecurityDescriptor: rights.0,
        bInheritHandle: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This identity in the form that Windows writes into the text of rights.
    ///
    /// Windows gives a short name to some identities. The first administrator of a computer is `LA`, for example.
    fn in_rights(identity: &str) -> String {
        let rights = rights::binary(&format!("D:(A;;GA;;;{identity})")).unwrap();
        let text = rights::text(&rights, DACL_SECURITY_INFORMATION).unwrap();
        let (_, identity) = text.trim_end_matches(')').rsplit_once(';').unwrap();
        identity.to_owned()
    }

    /// All tests are in one function, because a session has only one hidden station.
    #[test]
    fn a_server_gets_its_own_desktop() {
        let user = Sid::of_user().unwrap();
        // The number 500 is the first administrator of the computer. The user can be this administrator.
        let user_text = user.to_string();
        let (computer, _) = user_text.rsplit_once('-').unwrap();
        let administrator = format!("{computer}-500");
        let current = || {
            // SAFETY: this function has no conditions. Its result needs no release.
            unsafe { GetProcessWindowStation() }
        };
        let before = current();

        // A different program made the station, and it did not think of apps.
        let other = Station::open(&format!("D:(A;;GA;;;{user})(A;;GA;;;{administrator})")).unwrap();
        let server = Sid::of_test();
        let first = Desktop::new(&user, &server).unwrap();
        let rights = rights_of(other.handle(), DACL_SECURITY_INFORMATION).unwrap();
        assert!(formats::permits_all_apps(&rights), "{rights}");
        for identity in [&user_text, &administrator] {
            assert!(
                formats::permits(&rights, &in_rights(identity)),
                "{identity}: {rights}"
            );
        }

        let second = Desktop::new(&user, &server).unwrap();
        assert_ne!(first.name(), second.name());
        for desktop in [&first, &second] {
            let (station, name) = desktop.name().split_once('\\').unwrap();
            assert_eq!(station, name_of(other.handle()).unwrap());
            assert!(!station.eq_ignore_ascii_case("WinSta0"), "{station}");
            assert!(name.starts_with("gsm-"), "{name}");
        }
        // The software itself stays on its station.
        assert_eq!(current(), before);
    }

    #[test]
    fn incorrect_rights_are_an_error() {
        assert!(Station::open("x").is_err());
        assert!(name_of(ptr::null_mut()).is_err());
        assert!(rights_of(ptr::null_mut(), DACL_SECURITY_INFORMATION).is_err());
    }
}
