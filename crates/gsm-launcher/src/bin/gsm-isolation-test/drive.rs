//! A virtual drive: a letter that shows a directory as the root of a drive.

use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

use crate::computer::run;

/// A virtual drive of this user. Rust removes it at the end.
#[derive(Debug)]
pub(crate) struct VirtualDrive {
    /// For example `S:`.
    letter: String,
    root: PathBuf,
}

impl VirtualDrive {
    pub(crate) fn new(directory: &Path) -> io::Result<Self> {
        let free = ('H'..='Z').rev().find(|letter| {
            let root = PathBuf::from(format!(r"{letter}:\"));
            matches!(root.try_exists(), Ok(false))
        });
        let letter = free.ok_or_else(|| io::Error::other("all drive letters are in use"))?;
        let letter = format!("{letter}:");
        run(Command::new("subst.exe").arg(&letter).arg(directory))?;
        Ok(Self {
            root: PathBuf::from(format!(r"{letter}\")),
            letter,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for VirtualDrive {
    fn drop(&mut self) {
        if let Err(error) = run(Command::new("subst.exe").arg(&self.letter).arg("/D")) {
            eprintln!("Remove the virtual drive {}: {error}", self.letter);
        }
    }
}
