//! The data of each dependency. The other modules contain no special code for one dependency.
//!
//! The sources and the test results are in `docs/research/dependency-installation.md`.

use gsm_core::{config::AddOn, dependency::Dependency};

/// A dependency on Windows 11.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WindowsPackage {
    /// The name in the signature of the installer. Windows shows the same name when it asks for administrator rights.
    pub(crate) publisher: &'static str,
    /// The identifier in the source `winget`.
    pub(crate) winget: String,
    /// The location where the publisher supplies its installer.
    pub(crate) source: Source,
    /// The windows of the installer that the user sees.
    pub(crate) dialog: Dialog,
    /// A property for Windows Installer.
    pub(crate) property: Option<&'static str>,
    pub(crate) updates: Updates,
}

/// The location where a publisher supplies the version, the address, and the checksum of its installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// The service of Eclipse Adoptium.
    Adoptium { version: u16 },
    /// The latest release of `cloudflared` on GitHub.
    Cloudflare,
    /// The package server of Tailscale.
    Tailscale,
    /// The last XNA Framework. Microsoft does not change this file.
    Xna,
}

/// The windows of an installer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialog {
    /// Only the progress.
    Progress,
    /// All windows, because the user must accept a license. The software never accepts it for the user.
    License,
}

/// The program or the person that updates a dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Updates {
    /// Only the user, with an installation method.
    User,
    /// The dependency can also update itself.
    Itself,
    /// There is no newer version.
    None,
}

/// A dependency on Arch Linux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArchPackage {
    /// The repository and the name. The repository makes sure that the package comes from Arch Linux.
    pub(crate) name: String,
    /// A command that is necessary after the installation.
    pub(crate) then: Option<&'static str>,
}

pub(crate) fn windows(dependency: Dependency) -> WindowsPackage {
    match dependency {
        Dependency::Java { version } => WindowsPackage {
            publisher: "Eclipse Foundation",
            winget: format!("EclipseAdoptium.Temurin.{version}.JRE"),
            source: Source::Adoptium { version },
            // The other features change `PATH` and `JAVA_HOME`, and start a `.jar` file after a double click.
            property: Some("ADDLOCAL=FeatureMain"),
            dialog: Dialog::Progress,
            updates: Updates::User,
        },
        Dependency::Xna => WindowsPackage {
            publisher: "Microsoft Corporation",
            winget: "Microsoft.XNARedist".to_owned(),
            source: Source::Xna,
            dialog: Dialog::License,
            property: None,
            updates: Updates::None,
        },
        Dependency::Cloudflared => WindowsPackage {
            publisher: "Cloudflare, Inc.",
            winget: "Cloudflare.cloudflared".to_owned(),
            source: Source::Cloudflare,
            dialog: Dialog::Progress,
            property: None,
            updates: Updates::User,
        },
        Dependency::Tailscale => WindowsPackage {
            publisher: "Tailscale Inc.",
            winget: "Tailscale.Tailscale".to_owned(),
            source: Source::Tailscale,
            dialog: Dialog::Progress,
            property: None,
            updates: Updates::Itself,
        },
    }
}

/// The result is `None` if the dependency is not necessary on Linux.
pub(crate) fn arch(dependency: Dependency) -> Option<ArchPackage> {
    let package = |name: &str| ArchPackage {
        name: format!("extra/{name}"),
        then: None,
    };
    match dependency {
        Dependency::Java { version } => Some(package(&format!("jre{version}-openjdk-headless"))),
        // The Terraria server for Linux contains its own replacement.
        Dependency::Xna => None,
        Dependency::Cloudflared => Some(package("cloudflared")),
        Dependency::Tailscale => Some(ArchPackage {
            // Arch Linux does not start a service after its installation.
            then: Some("sudo systemctl enable --now tailscaled"),
            ..package("tailscale")
        }),
    }
}

/// The add-on that needs a dependency. The result is `None` for a dependency of a game server.
pub(crate) fn add_on(dependency: Dependency) -> Option<AddOn> {
    match dependency {
        Dependency::Java { .. } | Dependency::Xna => None,
        Dependency::Cloudflared => Some(AddOn::Cloudflared),
        Dependency::Tailscale => Some(AddOn::Tailscale),
    }
}

/// The name of a dependency for the user.
pub(crate) fn name(dependency: Dependency) -> String {
    match dependency {
        Dependency::Java { version } => format!("Java {version}"),
        Dependency::Xna => "the XNA Framework".to_owned(),
        Dependency::Cloudflared => "cloudflared".to_owned(),
        Dependency::Tailscale => "Tailscale".to_owned(),
    }
}
