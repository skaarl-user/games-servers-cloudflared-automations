//! The packages of Arch Linux. The software only shows the command, because `pacman` owns all programs there (ADR 0005).

use std::path::{Path, PathBuf};

use crate::{Error, file_error, packages::ArchPackage, process, publisher::version_text};

/// The result is `None` if this computer does not have `pacman`.
pub(crate) fn find(root: &Path) -> Result<Option<PathBuf>, Error> {
    let program = root.join("usr/bin/pacman");
    let exists = program.try_exists().map_err(file_error(&program))?;
    Ok(exists.then_some(program))
}

/// Asks for the version of a package in the repository of Arch Linux.
pub(crate) async fn newest(program: &Path, package: &ArchPackage) -> Result<String, Error> {
    let output = process::query(program, ["-Si", &package.name]).await?;
    if !output.status.success() {
        return Err(Error::NoPackage {
            program: "pacman",
            package: package.name.clone(),
            advice: "Update the computer with `sudo pacman -Syu`, and then try again",
        });
    }
    version(&String::from_utf8_lossy(&output.stdout)).map_err(|problem| Error::Answer {
        publisher: "pacman",
        problem,
    })
}

fn version(output: &str) -> Result<String, String> {
    output
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(field, value)| (field.trim() == "Version").then_some(value.trim()))
        .ok_or_else(|| "there is no version".to_owned())
        .and_then(version_text)
        .map(str::to_owned)
}

/// The command that the user types.
pub(crate) fn command(package: &ArchPackage) -> String {
    let install = format!("sudo pacman -S {}", package.name);
    match package.then {
        Some(then) => format!("{install} && {then}"),
        None => install,
    }
}

#[cfg(test)]
mod tests {
    use gsm_core::dependency::Dependency;

    use super::*;
    use crate::packages;

    #[test]
    fn reads_the_version() {
        let output = "Repository      : extra\nName            : cloudflared\n\
                      Version         : 2026.12.2-1\nDescription     : Version : 1\n";
        assert_eq!(version(output).as_deref(), Ok("2026.12.2-1"));
        for output in ["", "Name : x\n", "Version :\n", "Version : 1 2\n"] {
            assert!(version(output).is_err(), "{output}");
        }
    }

    #[test]
    fn shows_the_command() {
        for (dependency, expected) in [
            (
                Dependency::Java { version: 25 },
                "sudo pacman -S extra/jre25-openjdk-headless",
            ),
            (Dependency::Cloudflared, "sudo pacman -S extra/cloudflared"),
            (
                Dependency::Tailscale,
                "sudo pacman -S extra/tailscale && sudo systemctl enable --now tailscaled",
            ),
        ] {
            assert_eq!(command(&packages::arch(dependency).unwrap()), expected);
        }
        assert_eq!(packages::arch(Dependency::Xna), None);
    }
}
