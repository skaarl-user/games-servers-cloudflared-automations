//! Reads the output of a game server. It is hostile data, and it can be endless.

use std::{
    collections::VecDeque,
    io::{self, BufRead},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use gsm_core::text::LogLine;
use tokio::sync::Notify;

/// The time between two groups of lines for the clients.
const INTERVAL: Duration = Duration::from_millis(100);
/// The maximum number of lines in one group. A server that makes a world can write more than 1000 lines in a second.
const MAX_GROUP: usize = 50;
/// The part of a long line that the software reads. [`LogLine`] uses at most this number of bytes.
const MAX_LINE_BYTES: usize = LogLine::MAX_CHARS * 4;

/// The lines that the clients did not get at this time.
#[derive(Debug, Default)]
struct Pending {
    lines: VecDeque<LogLine>,
    skipped: usize,
    is_complete: bool,
}

#[derive(Debug, Default)]
struct Shared {
    pending: Mutex<Pending>,
    changed: Notify,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut Pending)) {
        change(&mut self.pending.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_one();
    }
}

/// Reads all lines until the end of the output. `receive` gets them in small groups.
///
/// The function always reads the output, because a server whose output is full stops its work.
/// If the server writes too many lines, `receive` gets only the newest ones and the number of the others.
pub(crate) async fn read(
    output: impl BufRead + Send + 'static,
    mut receive: impl AsyncFnMut(Vec<LogLine>),
) {
    let shared = Arc::new(Shared::default());
    let writer = Arc::clone(&shared);
    // A thread, because the pipes of the standard library have no asynchronous functions.
    std::thread::spawn(move || {
        // An error is also the end of the output.
        let _ = read_lines(output, |line| {
            writer.change(|pending| {
                if pending.lines.len() == MAX_GROUP {
                    pending.lines.pop_front();
                    pending.skipped += 1;
                }
                pending.lines.push_back(line);
            });
        });
        writer.change(|pending| pending.is_complete = true);
    });
    loop {
        shared.changed.notified().await;
        let pending = {
            let mut pending = shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let is_complete = pending.is_complete;
            Pending {
                is_complete,
                ..std::mem::take(&mut *pending)
            }
        };
        let skipped = (pending.skipped > 0).then(|| {
            let message = format!(
                "[gsm] The software does not show {} lines here.",
                pending.skipped
            );
            LogLine::from(message)
        });
        let lines: Vec<_> = skipped.into_iter().chain(pending.lines).collect();
        if !lines.is_empty() {
            receive(lines).await;
        }
        if pending.is_complete {
            return;
        }
        tokio::time::sleep(INTERVAL).await;
    }
}

/// Reads lines with a limited size. The function removes the other bytes of a long line.
fn read_lines(mut output: impl BufRead, mut receive: impl FnMut(LogLine)) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        let bytes = match output.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if bytes.is_empty() {
            if !line.is_empty() {
                receive(LogLine::from_bytes(&line));
            }
            return Ok(());
        }
        let end = bytes.iter().position(|byte| *byte == b'\n');
        let part = &bytes[..end.unwrap_or(bytes.len())];
        let free = MAX_LINE_BYTES - line.len();
        line.extend_from_slice(&part[..part.len().min(free)]);
        let used = end.map_or(bytes.len(), |end| end + 1);
        output.consume(used);
        if end.is_some() {
            receive(LogLine::from_bytes(&line));
            line.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor, Write};

    use super::*;

    fn lines(output: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        // Each read gives a small part.
        let output = BufReader::with_capacity(3, Cursor::new(output.to_vec()));
        read_lines(output, |line| lines.push(line.into())).unwrap();
        lines
    }

    #[test]
    fn divides_the_output_into_lines() {
        assert_eq!(lines(b""), [""; 0]);
        assert_eq!(lines(b"one\r\ntwo\n\nend"), ["one", "two", "", "end"]);
        assert_eq!(lines("olá\n".as_bytes()), ["olá"]);
    }

    #[test]
    fn a_line_without_an_end_does_not_use_much_memory() {
        let output = [vec![b'a'; 1_000_000], b"\nnext\n".to_vec()].concat();
        let lines = lines(&output);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), LogLine::MAX_CHARS);
        assert_eq!(lines[1], "next");
    }

    #[tokio::test]
    async fn shows_the_newest_lines_of_a_server_that_writes_too_much() {
        let lines: Vec<_> = (0..100_000).map(|number| number.to_string()).collect();
        let output = lines.join("\n");
        let mut received = Vec::new();
        read(Cursor::new(output), async |lines| received.extend(lines)).await;
        assert!(received.len() < 10_000, "{}", received.len());
        assert_eq!(received.last().unwrap().as_str(), "99999");
        let skipped = received
            .iter()
            .filter(|line| line.as_str().contains("not show"));
        assert!(skipped.count() > 0);
    }

    #[tokio::test]
    async fn shows_the_first_line_immediately() {
        let (reader, mut writer) = io::pipe().unwrap();
        writer.write_all(b"first\n").unwrap();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        let task = tokio::spawn(read(BufReader::new(reader), async move |lines| {
            sender.send(lines).await.unwrap();
        }));
        assert_eq!(receiver.recv().await.unwrap()[0].as_str(), "first");
        drop(writer);
        task.await.unwrap();
        assert_eq!(receiver.recv().await, None);
    }
}
