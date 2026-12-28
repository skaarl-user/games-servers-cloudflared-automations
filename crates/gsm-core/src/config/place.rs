use super::Key;

/// The location of an override file in a configuration directory.
///
/// The derived order is the order of ADR 0008: first the files of the module,
/// then the files of each feature. The names have the order of their bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    module: String,
    feature: Option<String>,
    file: String,
}

impl Place {
    /// Reads a relative path with the separator `/`.
    pub(crate) fn parse(relative_path: &str) -> Result<Self, String> {
        let segments: Vec<&str> = relative_path.split('/').collect();
        let (module, feature, file) = match segments.as_slice() {
            [module, file] => (*module, None, *file),
            [module, feature, file] => (*module, Some(*feature), *file),
            _ => return Err(WRONG_DIRECTORY.to_owned()),
        };
        let place = Self {
            module: directory_name(module)?,
            feature: feature.map(directory_name).transpose()?,
            file: file.to_owned(),
        };
        if is_file_name(file) {
            Ok(place)
        } else {
            Err(WRONG_FILE_NAME.to_owned())
        }
    }

    /// The table that contains all values of the file.
    pub(crate) fn table(&self) -> Key {
        Key::new(
            [Some(&self.module), self.feature.as_ref()]
                .into_iter()
                .flatten()
                .cloned()
                .collect(),
        )
    }
}

const WRONG_DIRECTORY: &str = "the file is in an incorrect directory. \
    Use `<module>.d/NN-name.conf` or `<module>.d/<feature>.d/NN-name.conf`";
const WRONG_FILE_NAME: &str = "the file name is incorrect. \
    Use two digits, a hyphen, a name, and `.conf`, for example `50-local.conf`";

/// Tells if a file name has the extension of an override file.
///
/// The software ignores all other files, for example the copies that an editor makes.
/// An extension in capital letters is not ignored, because [`resolve`](super::resolve()) must report it.
#[must_use]
pub fn is_override_file(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("conf"))
}

fn directory_name(segment: &str) -> Result<String, String> {
    segment
        .strip_suffix(".d")
        .filter(|name| is_plain(name))
        .map(str::to_owned)
        .ok_or_else(|| WRONG_DIRECTORY.to_owned())
}

fn is_file_name(name: &str) -> bool {
    name.strip_suffix(".conf")
        .and_then(|stem| stem.split_once('-'))
        .is_some_and(|(number, name)| {
            number.len() == 2 && number.bytes().all(|byte| byte.is_ascii_digit()) && is_plain(name)
        })
}

fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_two_path_formats() {
        let module = Place::parse("daemon.d/50-gui.conf").unwrap();
        assert_eq!(module.table().to_string(), "daemon");
        let feature = Place::parse("servers.d/survival.d/50-gui.conf").unwrap();
        assert_eq!(feature.table().to_string(), "servers.survival");
    }

    #[test]
    fn rejects_an_incorrect_directory() {
        for path in [
            "50-gui.conf",
            "daemon/50-gui.conf",
            ".d/50-gui.conf",
            "daemon.d/a.d/b.d/50-gui.conf",
            "servers.d/survival/50-gui.conf",
            "servers.d/../50-gui.conf",
        ] {
            assert_eq!(
                Place::parse(path),
                Err(WRONG_DIRECTORY.to_owned()),
                "{path}"
            );
        }
    }

    #[test]
    fn rejects_an_incorrect_file_name() {
        for name in [
            "gui.conf",
            "5-gui.conf",
            "050-gui.conf",
            "50_gui.conf",
            "50-.conf",
            "50-my gui.conf",
            "50-gui.CONF",
            "x0-gui.conf",
        ] {
            let path = format!("daemon.d/{name}");
            assert_eq!(
                Place::parse(&path),
                Err(WRONG_FILE_NAME.to_owned()),
                "{path}"
            );
        }
    }

    #[test]
    fn the_files_of_the_module_come_before_the_features() {
        let mut places = [
            "servers.d/a.d/10-x.conf",
            "servers.d/99-z.conf",
            "servers.d/10-b.conf",
            "servers.d/10-a.conf",
            "addons.d/99-z.conf",
        ]
        .map(|path| Place::parse(path).unwrap());
        places.sort();
        let order: Vec<_> = places
            .iter()
            .map(|place| (place.table().to_string(), place.file.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                ("addons".to_owned(), "99-z.conf"),
                ("servers".to_owned(), "10-a.conf"),
                ("servers".to_owned(), "10-b.conf"),
                ("servers".to_owned(), "99-z.conf"),
                ("servers.a".to_owned(), "10-x.conf"),
            ]
        );
    }

    #[test]
    fn recognizes_only_the_extension_conf() {
        assert!(is_override_file("50-gui.conf"));
        assert!(is_override_file("50-gui.CONF"));
        for name in ["50-gui.conf~", "50-gui.conf.pacnew", "conf", "README.md"] {
            assert!(!is_override_file(name), "{name}");
        }
    }
}
