//! The output for the user, and the questions to the user.

use std::{
    fmt,
    io::{self, BufRead, IsTerminal, Write},
};

/// The program stops with an error.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The text for the user.
    Message(String),
    /// Nobody reads the output, for example after `gsm list | head -1`. This is not a problem for the user.
    OutputClosed,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::BrokenPipe {
            Self::OutputClosed
        } else {
            Self::Message(format!("the program cannot use the terminal: {error}"))
        }
    }
}

/// Shows one line or a block of lines.
pub(crate) fn show(text: impl fmt::Display) -> Result<(), Failure> {
    Ok(writeln!(io::stdout(), "{text}")?)
}

/// Shows a message of the daemon as a sentence.
pub(crate) fn notice(message: &str) -> Result<(), Failure> {
    show(sentence(message))
}

/// Shows a problem. The output of a command for a different program does not contain it.
pub(crate) fn warn(message: &str) -> Result<(), Failure> {
    Ok(writeln!(io::stderr(), "Warning: {}", sentence(message))?)
}

/// Makes a sentence from a message that starts with a small letter and has no period.
pub(crate) fn sentence(message: &str) -> String {
    let mut characters = message.trim_end().chars();
    let first = characters.next().map(char::to_uppercase);
    let mut sentence: String = first.into_iter().flatten().chain(characters).collect();
    if !sentence.ends_with(['.', '!', '?', '`', ':']) {
        sentence.push('.');
    }
    sentence
}

/// Shows the progress of longer work in one line. Without a terminal, it shows nothing.
#[derive(Debug, Default)]
pub(crate) struct ProgressLine {
    width: usize,
}

impl ProgressLine {
    pub(crate) fn set(&mut self, done: u64, total: Option<u64>) -> Result<(), Failure> {
        if !io::stderr().is_terminal() {
            return Ok(());
        }
        let text = match total {
            Some(total) => format!("{} of {}", bytes(done), bytes(total)),
            None => bytes(done),
        };
        let width = text.len();
        write!(io::stderr(), "\r{text:old$}", old = self.width)?;
        io::stderr().flush()?;
        self.width = width;
        Ok(())
    }

    /// Removes the line before a different output.
    pub(crate) fn clear(&mut self) -> Result<(), Failure> {
        if self.width > 0 {
            write!(io::stderr(), "\r{:width$}\r", "", width = self.width)?;
            io::stderr().flush()?;
            self.width = 0;
        }
        Ok(())
    }
}

/// Tells if a person can answer a question.
pub(crate) fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// Asks the user, and reads one line.
///
/// `option` is the option of the command that gives the answer without a question.
pub(crate) fn ask(question: &str, option: &str) -> Result<String, Failure> {
    if !is_interactive() {
        return Err(format!("the program cannot ask you a question here. Use {option}").into());
    }
    // The question goes to the terminal also if a different program reads the output.
    write!(io::stderr(), "{question} ")?;
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

/// Asks a question that the user answers with `yes`. All other answers are `no`.
pub(crate) fn confirm(question: &str, option: &str) -> Result<bool, Failure> {
    let answer = ask(&format!("{question} Type `yes` or `no`:"), option)?;
    Ok(answer.eq_ignore_ascii_case("yes"))
}

/// Puts the cells of a table below each other.
pub(crate) fn table<const N: usize>(rows: &[[String; N]]) -> String {
    let width = |column: usize| {
        let cells = rows.iter().map(|row| row[column].chars().count());
        cells.max().unwrap_or(0)
    };
    let widths: Vec<_> = (0..N).map(width).collect();
    let line = |row: &[String; N]| {
        let cells = row.iter().zip(&widths);
        let cells = cells.map(|(cell, width)| format!("{cell:width$}"));
        cells.collect::<Vec<_>>().join("  ").trim_end().to_owned()
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// A number of bytes for the user, for example `56.4 MB`.
pub(crate) fn bytes(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1_000_000_000, "GB"), (1_000_000, "MB"), (1000, "kB")];
    for (size, unit) in UNITS {
        if bytes >= size {
            let tenths = bytes / (size / 10);
            return format!("{}.{} {unit}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} bytes")
}

/// The age of something, for example `3 hours ago`. The two times are in milliseconds after 1970.
pub(crate) fn age(time: u64, now: u64) -> String {
    let seconds = now.saturating_sub(time) / 1000;
    let (number, unit) = match seconds {
        0..60 => return "less than a minute ago".to_owned(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {unit}{plural} ago")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_sentence() {
        assert_eq!(sentence("the server stopped"), "The server stopped.");
        assert_eq!(
            sentence("do this. Then use `gsm list`"),
            "Do this. Then use `gsm list`"
        );
        assert_eq!(sentence("Done."), "Done.");
        assert_eq!(sentence(""), ".");
    }

    #[test]
    fn puts_the_cells_below_each_other() {
        let rows = [["NAME", "PORT"], ["survival", "25565"], ["é", ""]];
        let rows = rows.map(|row| row.map(str::to_owned));
        assert_eq!(table(&rows), "NAME      PORT\nsurvival  25565\né");
    }

    #[test]
    fn writes_sizes_and_ages() {
        assert_eq!(bytes(999), "999 bytes");
        assert_eq!(bytes(1000), "1.0 kB");
        assert_eq!(bytes(56_499_999), "56.4 MB");
        assert_eq!(bytes(2_000_000_000), "2.0 GB");
        let minute = 60_000;
        assert_eq!(age(minute, minute + 59_999), "less than a minute ago");
        assert_eq!(age(0, minute), "1 minute ago");
        assert_eq!(age(0, 119 * minute), "1 hour ago");
        assert_eq!(age(0, 48 * 60 * minute), "2 days ago");
        // The clock of the computer changed.
        assert_eq!(age(minute, 0), "less than a minute ago");
    }
}
