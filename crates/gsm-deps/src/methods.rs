use gsm_core::dependency::{InstallationMethod, InstallationStart};

use crate::{
    Error,
    packages::{ArchPackage, Updates, WindowsPackage},
    pacman,
    publisher::Installer,
};

/// The identifiers of the installation methods.
pub(crate) const WINGET: &str = "winget";
pub(crate) const DOWNLOAD: &str = "download";
pub(crate) const PACMAN: &str = "pacman";

/// The installation methods of this computer for one dependency.
#[derive(Debug, Default)]
pub struct Methods {
    /// The methods that the user can select. The recommended method is the first.
    pub available: Vec<InstallationMethod>,
    /// The causes why a method of this computer does not operate now. Show them to the user.
    pub problems: Vec<Error>,
}

impl Methods {
    /// The methods must be in the order of their recommendation.
    pub(crate) fn new(
        results: impl IntoIterator<Item = Result<InstallationMethod, Error>>,
    ) -> Self {
        let mut methods = Self::default();
        for result in results {
            match result {
                Ok(method) => methods.available.push(InstallationMethod {
                    recommended: methods.available.is_empty(),
                    ..method
                }),
                Err(problem) => methods.problems.push(problem),
            }
        }
        methods
    }
}

pub(crate) fn winget(package: &WindowsPackage, version: String) -> InstallationMethod {
    InstallationMethod {
        id: WINGET.to_owned(),
        source: format!(
            "`winget`, the package manager of Microsoft (package `{}`)",
            package.winget
        ),
        publisher: package.publisher.to_owned(),
        version: Some(version),
        needs_administrator: true,
        updated_by: windows_updates(package.updates, "this method or `winget upgrade`"),
        recommended: false,
        start: InstallationStart::Software,
    }
}

pub(crate) fn download(package: &WindowsPackage, installer: Installer) -> InstallationMethod {
    let url = &installer.download.url;
    let host = url.split('/').nth(2).unwrap_or(url);
    InstallationMethod {
        id: DOWNLOAD.to_owned(),
        source: format!("The installer of the publisher from `{host}`"),
        publisher: package.publisher.to_owned(),
        version: Some(installer.version),
        needs_administrator: true,
        updated_by: windows_updates(package.updates, "this method"),
        recommended: false,
        start: InstallationStart::Software,
    }
}

fn windows_updates(updates: Updates, method: &str) -> String {
    match updates {
        Updates::User => format!("You, with {method}"),
        Updates::Itself => {
            format!(
                "The program itself, if its automatic updates are on. If not, you with {method}"
            )
        }
        Updates::None => "Nobody. This is the last version".to_owned(),
    }
}

pub(crate) fn pacman(package: &ArchPackage, version: String) -> InstallationMethod {
    InstallationMethod {
        id: PACMAN.to_owned(),
        source: format!("The package `{}` of Arch Linux", package.name),
        publisher: "Arch Linux".to_owned(),
        version: Some(version),
        needs_administrator: true,
        updated_by: "`pacman`, together with the full system".to_owned(),
        recommended: false,
        start: InstallationStart::User {
            command: pacman::command(package),
        },
    }
}
