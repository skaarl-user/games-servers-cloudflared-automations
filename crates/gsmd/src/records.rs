//! The private data of one game server. The game server cannot read or change it.

use std::{fs, io, path::PathBuf};

use aws_lc_rs::rand;
use gsm_core::text::Secret;
use gsm_games::InstalledFiles;
use gsm_os::private;

/// The letters and digits that a person cannot confuse. There are 32, so each byte gives a fair choice.
const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
/// The number of characters in a password. Each one gives 5 bits, and the total is 75 bits.
const PASSWORD_CHARACTERS: usize = 15;
const GROUP: usize = 5;

/// The records of one game server.
#[derive(Debug, Clone)]
pub(crate) struct Records {
    directory: PathBuf,
}

impl Records {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// The directory for the log of the server.
    pub(crate) fn directory(&self) -> io::Result<&PathBuf> {
        private::create_directory(&self.directory)?;
        Ok(&self.directory)
    }

    fn write(&self, name: &str, contents: &str) -> io::Result<()> {
        private::write(&self.directory()?.join(name), contents.as_bytes())
    }

    fn read(&self, name: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.directory.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result.map(Some),
        }
    }

    /// The server files that the software installed.
    pub(crate) fn installed(&self) -> Result<Option<InstalledFiles>, gsm_games::Error> {
        InstalledFiles::load(&self.directory.join(INSTALLED))
    }

    pub(crate) fn set_installed(&self, installed: &InstalledFiles) -> Result<(), String> {
        let directory = self.directory().map_err(|error| error.to_string())?;
        let result = installed.save(&directory.join(INSTALLED));
        result.map_err(|error| error.to_string())
    }

    /// The address of the agreement that the user accepted for this server.
    pub(crate) fn agreement(&self) -> io::Result<Option<String>> {
        self.read(AGREEMENT)
    }

    pub(crate) fn set_agreement(&self, url: &str) -> io::Result<()> {
        self.write(AGREEMENT, url)
    }

    /// The password for the players. The first call makes it.
    pub(crate) fn password(&self) -> io::Result<Secret> {
        match self.read(PASSWORD)? {
            Some(password) => Ok(Secret::new(password)),
            None => self.renew_password(),
        }
    }

    /// Makes a new password.
    pub(crate) fn renew_password(&self) -> io::Result<Secret> {
        let password = random_password()?;
        self.write(PASSWORD, password.expose())?;
        Ok(password)
    }

    /// Deletes all records.
    pub(crate) fn remove(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

const INSTALLED: &str = "installed.json";
const AGREEMENT: &str = "accepted-agreement";
const PASSWORD: &str = "password";

/// Makes a password that a person can read to a friend, for example `k7mpq-2xw9d-hj4tz`.
fn random_password() -> io::Result<Secret> {
    let mut bytes = [0; PASSWORD_CHARACTERS];
    rand::fill(&mut bytes)
        .map_err(|_| io::Error::other("the operating system supplies no random numbers"))?;
    let characters: Vec<_> = bytes
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect();
    let groups: Vec<String> = characters
        .chunks(GROUP)
        .map(|group| group.iter().collect())
        .collect();
    Ok(Secret::new(groups.join("-")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_password_is_different_and_readable() {
        let passwords = [(); 100].map(|()| random_password().unwrap());
        // No failure message shows a password.
        for (index, password) in passwords.iter().enumerate() {
            let text = password.expose();
            assert_eq!(text.len(), 17);
            assert!(!text.contains(['l', 'o', '0', '1']));
            assert!(!passwords[..index].contains(password));
        }
        let all: std::collections::BTreeSet<_> = ALPHABET.iter().collect();
        assert_eq!(all.len(), ALPHABET.len());
    }

    #[test]
    fn keeps_the_records_of_a_server() {
        let root = tempfile::tempdir().unwrap();
        let records = Records::new(root.path().join("servers/a"));
        assert!(records.installed().unwrap().is_none());
        assert_eq!(records.agreement().unwrap(), None);
        records.set_agreement("https://example.com").unwrap();
        assert_eq!(records.agreement().unwrap().unwrap(), "https://example.com");

        let password = records.password().unwrap();
        assert_eq!(records.password().unwrap(), password);
        let new = records.renew_password().unwrap();
        assert_ne!(new, password);
        assert_eq!(records.password().unwrap(), new);

        records.remove().unwrap();
        records.remove().unwrap();
        assert_eq!(records.agreement().unwrap(), None);
    }
}
