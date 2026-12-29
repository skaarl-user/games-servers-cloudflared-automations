use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use gsm_core::dependency::Dependency;

use crate::{Error, file_error};

/// The directories of this computer that can contain dependencies and package managers.
///
/// The software uses only these fixed locations. It does not search in `PATH`,
/// because a different program could put a file with the same name there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer(pub(crate) System);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum System {
    Windows {
        /// `C:\Program Files`. All apps can read this directory. Thus, an isolated game server can use Java there.
        programs: PathBuf,
        /// `C:\Program Files (x86)`
        programs_x86: PathBuf,
        /// `C:\Windows`
        windows: PathBuf,
        /// `C:\Users\<user>\AppData\Local`
        user_data: PathBuf,
    },
    Linux {
        /// The directory `/`. The tests use a different one.
        root: PathBuf,
    },
}

impl Computer {
    /// Finds the directories of this computer.
    ///
    /// `variable` supplies the environment variables. Only Windows needs them.
    ///
    /// # Errors
    ///
    /// Windows did not supply the absolute path of a directory.
    pub fn new(variable: impl Fn(&str) -> Option<OsString>) -> Result<Self, Error> {
        if cfg!(windows) {
            let directory = |name: &'static str| {
                variable(name)
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .ok_or(Error::NoDirectory(name))
            };
            Ok(Self(System::Windows {
                programs: directory("ProgramFiles")?,
                programs_x86: directory("ProgramFiles(x86)")?,
                windows: directory("SystemRoot")?,
                user_data: directory("LOCALAPPDATA")?,
            }))
        } else {
            Ok(Self(System::Linux { root: "/".into() }))
        }
    }

    /// Finds an installed dependency.
    ///
    /// The result is the full path of its program. For the XNA Framework, it is the path of its main file.
    ///
    /// # Errors
    ///
    /// The operating system refused the search. A dependency that is not installed is not an error.
    pub fn find(&self, dependency: Dependency) -> Result<Option<PathBuf>, Error> {
        let candidates = match (&self.0, dependency) {
            (System::Windows { programs, .. }, Dependency::Java { version }) => {
                let directory = programs.join("Eclipse Adoptium");
                return newest_java(&directory, version).map_err(file_error(&directory));
            }
            // The .NET Framework loads the XNA Framework from this directory.
            (System::Windows { windows, .. }, Dependency::Xna) => vec![windows.join(
                "Microsoft.NET/assembly/GAC_32/Microsoft.Xna.Framework\
                 /v4.0_4.0.0.0__842cf8be1de50553/Microsoft.Xna.Framework.dll",
            )],
            // The installer of Cloudflare for 64 bits also uses the directory for 32 bits.
            (
                System::Windows {
                    programs,
                    programs_x86,
                    ..
                },
                Dependency::Cloudflared,
            ) => [programs_x86, programs]
                .map(|directory| directory.join("cloudflared/cloudflared.exe"))
                .into(),
            (System::Windows { programs, .. }, Dependency::Tailscale) => {
                vec![programs.join("Tailscale/tailscale.exe")]
            }
            // Arch Linux has a fixed directory for each version.
            (System::Linux { root }, Dependency::Java { version }) => ["bin/java", "jre/bin/java"]
                .map(|program| root.join(format!("usr/lib/jvm/java-{version}-openjdk/{program}")))
                .into(),
            (System::Linux { .. }, Dependency::Xna) => Vec::new(),
            (System::Linux { root }, Dependency::Cloudflared) => {
                vec![root.join("usr/bin/cloudflared")]
            }
            (System::Linux { root }, Dependency::Tailscale) => {
                vec![root.join("usr/bin/tailscale")]
            }
        };
        for candidate in candidates {
            if candidate.try_exists().map_err(file_error(&candidate))? {
                return Ok(Some(native(&candidate)));
            }
        }
        Ok(None)
    }
}

/// Finds the newest installation of one major version of Java.
fn newest_java(directory: &Path, major: u16) -> io::Result<Option<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        entries => entries?,
    };
    let mut newest = None;
    for entry in entries {
        let home = entry?.path();
        let release = match fs::read_to_string(home.join("release")) {
            // A directory without this file can stay after the removal of Java.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            release => release?,
        };
        let program = home.join("bin/java.exe");
        let version = java_version(&release).filter(|version| version.first() == Some(&major));
        if version.is_some() && program.try_exists()? {
            newest = newest.max(version.map(|version| (version, program)));
        }
    }
    Ok(newest.map(|(_, program)| native(&program)))
}

/// Reads the version from the file `release` of a Java installation.
///
/// Java 8 calls itself `1.8.0_514`. The result does not contain the first `1`.
fn java_version(release: &str) -> Option<Vec<u16>> {
    let text = release
        .lines()
        .find_map(|line| line.strip_prefix("JAVA_VERSION="))?
        .trim_matches('"');
    text.strip_prefix("1.")
        .unwrap_or(text)
        .split(['.', '_'])
        .map(|number| number.parse().ok())
        .collect()
}

/// Writes all separators of a path in the form of the operating system.
fn native(path: &Path) -> PathBuf {
    path.components().collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Computer {
        /// A Windows computer in a directory for a test.
        pub(crate) fn windows(root: &Path) -> Self {
            Self(System::Windows {
                programs: root.join("Program Files"),
                programs_x86: root.join("Program Files (x86)"),
                windows: root.join("Windows"),
                user_data: root.join("Users/user/AppData/Local"),
            })
        }

        /// A Linux computer in a directory for a test.
        pub(crate) fn linux(root: &Path) -> Self {
            Self(System::Linux { root: root.into() })
        }
    }

    pub(crate) fn put(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn java(root: &Path, name: &str, version: &str) -> PathBuf {
        let home = root.join("Program Files/Eclipse Adoptium").join(name);
        put(
            &home.join("release"),
            &format!("IMPLEMENTOR=\"Eclipse Adoptium\"\nJAVA_VERSION=\"{version}\"\nLIBC=\"x\"\n"),
        );
        let program = home.join("bin/java.exe");
        put(&program, "");
        program
    }

    #[test]
    fn finds_nothing_on_an_empty_computer() {
        let root = tempfile::tempdir().unwrap();
        for computer in [
            Computer::windows(root.path()),
            Computer::linux(root.path()),
            Computer::windows(&root.path().join("missing")),
        ] {
            for dependency in [
                Dependency::Java { version: 25 },
                Dependency::Xna,
                Dependency::Cloudflared,
                Dependency::Tailscale,
            ] {
                assert_eq!(computer.find(dependency).unwrap(), None, "{dependency:?}");
            }
        }
    }

    #[test]
    fn finds_only_the_necessary_java_version_on_windows() {
        let root = tempfile::tempdir().unwrap();
        let computer = Computer::windows(root.path());
        let find = |version| computer.find(Dependency::Java { version }).unwrap();

        let java_8 = java(root.path(), "jre-8.0.514.1-hotspot", "1.8.0_514");
        java(root.path(), "jre-25.0.5.8-hotspot", "25.0.5");
        java(root.path(), "jdk-25.0.10.1-hotspot", "25.0.9");
        let java_25 = java(root.path(), "jre-25.0.5.10002-hotspot", "25.0.10.1");
        java(root.path(), "jre-2.5-hotspot", "2.5");
        assert_eq!(find(8), Some(java_8));
        assert_eq!(find(25), Some(java_25));
        for version in [1, 5, 21, 251] {
            assert_eq!(find(version), None, "{version}");
        }
    }

    #[test]
    fn ignores_an_incomplete_java() {
        let root = tempfile::tempdir().unwrap();
        let program = java(root.path(), "no-program", "25.0.5");
        fs::remove_file(program).unwrap();
        let program = java(root.path(), "no-release", "25.0.5");
        fs::remove_file(program.parent().unwrap().with_file_name("release")).unwrap();
        java(root.path(), "no-number", "25-ea");
        java(root.path(), "no-version", "");
        let computer = Computer::windows(root.path());
        let found = computer.find(Dependency::Java { version: 25 }).unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn finds_the_other_dependencies() {
        let root = tempfile::tempdir().unwrap();
        let windows = Computer::windows(root.path());
        let linux = Computer::linux(root.path());
        for (computer, dependency, file) in [
            (
                &windows,
                Dependency::Xna,
                "Windows/Microsoft.NET/assembly/GAC_32/Microsoft.Xna.Framework/\
                 v4.0_4.0.0.0__842cf8be1de50553/Microsoft.Xna.Framework.dll",
            ),
            (
                &windows,
                Dependency::Cloudflared,
                "Program Files/cloudflared/cloudflared.exe",
            ),
            (
                &windows,
                Dependency::Cloudflared,
                "Program Files (x86)/cloudflared/cloudflared.exe",
            ),
            (
                &windows,
                Dependency::Tailscale,
                "Program Files/Tailscale/tailscale.exe",
            ),
            (
                &linux,
                Dependency::Java { version: 25 },
                "usr/lib/jvm/java-25-openjdk/bin/java",
            ),
            (
                &linux,
                Dependency::Java { version: 8 },
                "usr/lib/jvm/java-8-openjdk/jre/bin/java",
            ),
            (&linux, Dependency::Cloudflared, "usr/bin/cloudflared"),
            (&linux, Dependency::Tailscale, "usr/bin/tailscale"),
        ] {
            let file = root.path().join(file);
            put(&file, "");
            assert_eq!(computer.find(dependency).unwrap(), Some(file));
        }
    }

    /// An error is not the same as a dependency that is not installed.
    #[test]
    fn reports_a_search_that_failed() {
        let root = tempfile::tempdir().unwrap();
        put(&root.path().join("Program Files/Eclipse Adoptium"), "");
        let computer = Computer::windows(root.path());
        assert!(computer.find(Dependency::Java { version: 25 }).is_err());
    }

    #[test]
    fn windows_must_supply_absolute_directories() {
        let supply = |value: &'static str| move |_: &str| Some(OsString::from(value));
        let result = Computer::new(supply("relative"));
        assert_eq!(result.is_err(), cfg!(windows));
        assert_eq!(Computer::new(|_| None).is_err(), cfg!(windows));
        assert!(Computer::new(supply(if cfg!(windows) { r"C:\x" } else { "/x" })).is_ok());
    }
}
