//! The installation with `winget`, the package manager of Microsoft.
//!
//! `winget` verifies the checksum of each installer itself. The options are in
//! <https://learn.microsoft.com/en-us/windows/package-manager/winget/>.

use std::path::{Path, PathBuf};

use crate::{
    Error, Failure,
    packages::{Dialog, WindowsPackage},
    process,
    publisher::version_text,
    windows_installer,
};

/// The result is `None` if this computer does not have `winget`.
pub(crate) fn find(user_data: &Path) -> Option<PathBuf> {
    let program = user_data.join("Microsoft/WindowsApps/winget.exe");
    // Windows cannot open this file like a usual file, because it is a link to an app.
    program.symlink_metadata().is_ok().then_some(program)
}

/// Asks for the newest version of a package.
pub(crate) async fn newest(program: &Path, package: &WindowsPackage) -> Result<String, Error> {
    let arguments = ["show", "--versions"].into_iter().chain(selection(package));
    let output = process::query(program, arguments).await?;
    let code = output.status.code().unwrap_or(-1).cast_unsigned();
    if code == NO_PACKAGE {
        return Err(Error::NoPackage {
            program: "winget",
            package: package.winget.clone(),
            advice: "Select a different installation method",
        });
    }
    result(code)?;
    newest_version(&String::from_utf8_lossy(&output.stdout)).map_err(|problem| Error::Answer {
        publisher: "winget",
        problem,
    })
}

/// Reads the table of versions. The newest version is the first.
///
/// The text above the line of hyphens is in the language of the user. Thus, the software does not read it.
fn newest_version(output: &str) -> Result<String, String> {
    let is_line = |line: &str| !line.is_empty() && line.chars().all(|character| character == '-');
    output
        .lines()
        .skip_while(|line| !is_line(line.trim()))
        .nth(1)
        .and_then(|line| line.split_whitespace().next())
        .ok_or_else(|| "there is no table of versions".to_owned())
        .and_then(version_text)
        .map(str::to_owned)
}

/// Installs the newest version, or updates the installed version.
pub(crate) async fn install(program: &Path, package: &WindowsPackage) -> Result<(), Error> {
    let code = process::install(program, install_arguments(package)).await?;
    Ok(result(code)?)
}

fn install_arguments(package: &WindowsPackage) -> Vec<String> {
    let mut arguments = vec!["install".to_owned()];
    arguments.extend(selection(package).map(str::to_owned));
    // Without this option, `winget` can select a program file that each program of the user can change.
    arguments.extend(["--installer-type", "wix"].map(str::to_owned));
    match (package.dialog, package.property) {
        (Dialog::License, _) => arguments.push("--interactive".to_owned()),
        (Dialog::Progress, None) => {}
        (Dialog::Progress, Some(_)) => arguments.extend([
            "--override".to_owned(),
            windows_installer::options(package).join(" "),
        ]),
    }
    arguments
}

/// The options that select one package. They permit no question, because the user cannot see it.
fn selection(package: &WindowsPackage) -> impl Iterator<Item = &str> {
    [
        "--id",
        &package.winget,
        "--exact",
        "--source",
        "winget",
        "--disable-interactivity",
    ]
    .into_iter()
}

const NO_PACKAGE: u32 = 0x8A15_0014;

/// The exit codes are in <https://github.com/microsoft/winget-cli/blob/master/doc/windows/package-manager/winget/returnCodes.md>.
fn result(code: u32) -> Result<(), Failure> {
    match code {
        // The last three codes: the newest version is already on the computer.
        0 | 0x8A15_002B | 0x8A15_0061 | 0x8A15_010D => Ok(()),
        0x8A15_0005 | 0x8A15_010C => Err(Failure::Canceled),
        0x8A15_0102 => Err(Failure::Busy),
        0x8A15_003A | 0x8A15_010F => Err(Failure::Policy),
        0x8A15_0011 => Err(Failure::Checksum),
        0x8A15_0008 | 0x8A15_000F | 0x8A15_0045 | 0x8A15_004B | 0x8A15_0107 => {
            Err(Failure::Download)
        }
        code => Err(Failure::Code {
            program: "winget",
            code: format!("{code:#010X}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use gsm_core::dependency::Dependency;

    use super::*;
    use crate::packages;

    #[test]
    fn reads_the_newest_version_in_each_language() {
        for output in [
            "Found cloudflared [Cloudflare.cloudflared]\r\nVersion\r\n---------\r\n2026.12.2\r\n2026.12.1\r\n",
            "Encontrado cloudflared [Cloudflare.cloudflared]\nVersão    Canal\n---------------\n2026.12.2 beta\n",
            "\u{feff}- \\ |\n\nA - B\n  -\n2026.12.2",
        ] {
            assert_eq!(
                newest_version(output).as_deref(),
                Ok("2026.12.2"),
                "{output}"
            );
        }
        for output in [
            "",
            "Version\n2026.12.2\n",
            "Version\n----\n",
            "-\n\u{1b}[31m1\n",
        ] {
            assert!(newest_version(output).is_err(), "{output}");
        }
    }

    #[test]
    fn selects_the_installer_for_all_users() {
        let arguments = |dependency| install_arguments(&packages::windows(dependency)).join(" ");
        let start = |id: &str| {
            format!(
                "install --id {id} --exact --source winget --disable-interactivity --installer-type wix"
            )
        };
        assert_eq!(
            arguments(Dependency::Cloudflared),
            start("Cloudflare.cloudflared")
        );
        assert_eq!(
            arguments(Dependency::Tailscale),
            start("Tailscale.Tailscale")
        );
        // The user reads the license of Microsoft.
        assert_eq!(
            arguments(Dependency::Xna),
            format!("{} --interactive", start("Microsoft.XNARedist"))
        );
        assert_eq!(
            arguments(Dependency::Java { version: 25 }),
            format!(
                "{} --override /passive /norestart ADDLOCAL=FeatureMain",
                start("EclipseAdoptium.Temurin.25.JRE")
            )
        );
    }

    /// Our software must not accept an agreement for the user, and it must not disable a check.
    #[test]
    fn uses_no_dangerous_option() {
        for dependency in [
            Dependency::Java { version: 8 },
            Dependency::Xna,
            Dependency::Cloudflared,
            Dependency::Tailscale,
        ] {
            let arguments = install_arguments(&packages::windows(dependency)).join(" ");
            for option in ["--accept", "--ignore", "--force", "--silent", "/quiet"] {
                assert!(!arguments.contains(option), "{arguments}");
            }
        }
    }

    #[test]
    fn explains_the_exit_codes() {
        // The last three codes: the newest version is already there.
        for code in [0, 0x8A15_002B, 0x8A15_0061, 0x8A15_010D] {
            assert_eq!(result(code), Ok(()));
        }
        for (code, failure) in [
            (0x8A15_010C, Failure::Canceled),
            (0x8A15_0102, Failure::Busy),
            (0x8A15_010F, Failure::Policy),
            (0x8A15_0011, Failure::Checksum),
            (0x8A15_0008, Failure::Download),
        ] {
            assert_eq!(result(code), Err(failure));
        }
        let failure = result(0x8A15_0006).unwrap_err();
        assert_eq!(
            failure.to_string(),
            "`winget` failed with the code 0x8A150006"
        );
        assert!(result(1).is_err());
    }
}
