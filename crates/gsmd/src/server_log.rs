//! The log of one game server: the newest lines in the memory, and a file for later.

use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

use gsm_core::{message::MAX_LOG_LINES, text::LogLine};

/// The software keeps two files with this size. Thus, a hacked game server cannot fill the disk with its log.
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
/// The part of the file that the software reads at its start. It contains more than [`MAX_LOG_LINES`] usual lines.
const TAIL_BYTES: u64 = 256 * 1024;
const NAME: &str = "console.log";
const OLD_NAME: &str = "console.old.log";

/// The log of one game server.
#[derive(Debug, Default)]
pub(crate) struct ServerLog {
    lines: VecDeque<LogLine>,
    directory: PathBuf,
    /// The software opens the file only when it writes the first line.
    file: Option<File>,
    bytes: u64,
}

impl ServerLog {
    /// Reads the newest lines of the log in this directory.
    pub(crate) fn open(directory: PathBuf) -> Self {
        let mut log = Self {
            directory,
            ..Self::default()
        };
        // A log is not necessary for the operation. Thus, a damaged file only gives an empty log.
        if let Ok(text) = log.tail() {
            for line in text.split(|byte| *byte == b'\n') {
                if !line.is_empty() {
                    log.remember(LogLine::from_bytes(line));
                }
            }
        }
        log
    }

    fn tail(&mut self) -> io::Result<Vec<u8>> {
        let mut file = File::open(self.directory.join(NAME))?;
        self.bytes = file.metadata()?.len();
        let start = self.bytes.saturating_sub(TAIL_BYTES);
        file.seek(SeekFrom::Start(start))?;
        let mut text = Vec::new();
        file.take(TAIL_BYTES).read_to_end(&mut text)?;
        if start > 0
            && let Some(end) = text.iter().position(|byte| *byte == b'\n')
        {
            // The first line is not complete.
            text.drain(..=end);
        }
        Ok(text)
    }

    /// The newest lines, with a maximum of [`MAX_LOG_LINES`].
    pub(crate) fn lines(&self) -> Vec<LogLine> {
        self.lines.iter().cloned().collect()
    }

    /// Adds lines.
    ///
    /// The lines are in the memory also after an error of the file.
    pub(crate) fn add(&mut self, lines: &[LogLine]) -> io::Result<()> {
        for line in lines {
            self.remember(line.clone());
        }
        let text: String = lines
            .iter()
            .flat_map(|line| [line.as_str(), "\n"])
            .collect();
        self.write(text.as_bytes()).inspect_err(|_| {
            // The next call opens the file again.
            self.file = None;
        })
    }

    fn remember(&mut self, line: LogLine) {
        if self.lines.len() == MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn write(&mut self, text: &[u8]) -> io::Result<()> {
        let path = self.directory.join(NAME);
        if self.bytes >= MAX_FILE_BYTES {
            self.file = None;
            fs::rename(&path, self.directory.join(OLD_NAME))?;
        }
        let file = match &mut self.file {
            Some(file) => file,
            closed => {
                let file = File::options().create(true).append(true).open(path)?;
                self.bytes = file.metadata()?.len();
                closed.insert(file)
            }
        };
        file.write_all(text)?;
        self.bytes += text.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> LogLine {
        text.to_owned().into()
    }

    #[test]
    fn a_new_daemon_shows_the_old_lines() {
        let root = tempfile::tempdir().unwrap();
        let open = || ServerLog::open(root.path().to_owned());
        assert_eq!(open().lines(), []);
        let mut log = open();
        log.add(&[line("a"), line("b")]).unwrap();
        log.add(&[line("c")]).unwrap();
        assert_eq!(log.lines(), ["a", "b", "c"].map(line));
        drop(log);
        let mut log = open();
        log.add(&[line("d")]).unwrap();
        assert_eq!(open().lines(), ["a", "b", "c", "d"].map(line));
    }

    #[test]
    fn keeps_only_the_newest_lines() {
        let root = tempfile::tempdir().unwrap();
        let mut log = ServerLog::open(root.path().to_owned());
        let lines: Vec<_> = (0..MAX_LOG_LINES + 5)
            .map(|number| line(&number.to_string()))
            .collect();
        log.add(&lines).unwrap();
        assert_eq!(log.lines(), lines[5..]);
        assert_eq!(ServerLog::open(root.path().to_owned()).lines(), lines[5..]);
    }

    #[test]
    fn the_files_have_a_maximum_size() {
        let root = tempfile::tempdir().unwrap();
        let mut log = ServerLog::open(root.path().to_owned());
        let lines = vec![line(&"a".repeat(1023)); 1024];
        for _ in 0..20 {
            log.add(&lines).unwrap();
        }
        let sizes =
            [NAME, OLD_NAME].map(|name| fs::metadata(root.path().join(name)).unwrap().len());
        assert!(
            sizes
                .iter()
                .all(|size| *size <= MAX_FILE_BYTES + 1024 * 1024)
        );
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
        // The end of a large file still starts with a complete line.
        assert!(
            ServerLog::open(root.path().to_owned())
                .lines()
                .iter()
                .all(|line| line.as_str().len() == 1023)
        );
    }
}
