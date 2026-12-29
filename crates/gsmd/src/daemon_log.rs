//! The log of the daemon.
//!
//! It contains no passwords, no console commands, and no data of a private file.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use gsm_core::config::LogLevel;

/// The software starts a new file at this size, and it keeps the last one.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const NAME: &str = "daemon.log";
const OLD_NAME: &str = "daemon.old.log";

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

#[derive(Debug)]
struct Log {
    file: File,
    level: LogLevel,
}

/// Opens the log in this directory. All messages before this call go only to the terminal.
pub(crate) fn open(directory: &Path) -> io::Result<()> {
    let path = directory.join(NAME);
    if fs::metadata(&path).is_ok_and(|file| file.len() >= MAX_FILE_BYTES) {
        fs::rename(&path, directory.join(OLD_NAME))?;
    }
    let file = File::options().create(true).append(true).open(path)?;
    let level = LogLevel::Info;
    // A second call in one process changes nothing.
    let _ = LOG.set(Mutex::new(Log { file, level }));
    Ok(())
}

/// Sets the least important level that the log contains.
pub(crate) fn set_level(level: LogLevel) {
    if let Some(log) = LOG.get() {
        log.lock().unwrap_or_else(PoisonError::into_inner).level = level;
    }
}

pub(crate) fn error(message: &str) {
    write(LogLevel::Error, message);
}

pub(crate) fn warn(message: &str) {
    write(LogLevel::Warn, message);
}

pub(crate) fn info(message: &str) {
    write(LogLevel::Info, message);
}

pub(crate) fn debug(message: &str) {
    write(LogLevel::Debug, message);
}

fn write(level: LogLevel, message: &str) {
    let Some(log) = LOG.get() else {
        eprintln!("{message}");
        return;
    };
    let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
    if level <= log.level {
        let line = format!("{} {level:?} {}\n", utc(SystemTime::now()), message.trim());
        // There is no other location for this problem.
        let _ = log.file.write_all(line.as_bytes());
    }
}

/// The time in the format of RFC 3339, for example `2026-12-29T04:05:06Z`.
fn utc(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // The algorithm `civil_from_days` of Howard Hinnant. Its year starts in March, so the leap day is the last day.
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn writes_the_time() {
        for (seconds, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_399, "2000-02-28T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_761_599, "2026-12-31T23:59:59Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
        ] {
            assert_eq!(utc(UNIX_EPOCH + Duration::from_secs(seconds)), text);
        }
    }
}
