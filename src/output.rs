//! Turns the raw output of a service into bounded, printable lines.

use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

use crate::supervisor::ServiceId;

#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix::{Handle, wait_for_input};
#[cfg(windows)]
use windows::{Handle, wait_for_input};

/// Longer lines are split, so one line cannot grow without limit.
const MAX_LINE_BYTES: usize = 4096;
const MAX_CHAR_BYTES: usize = 4;
const CHUNK_BYTES: usize = 8192;
const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// The largest pipe an ordinary user gets on Linux, so nothing written in time is lost.
const MAX_LATE_BYTES: usize = 1024 * 1024;
const TAB: &str = "    ";
const ESCAPE: char = '\x1b';
const BELL: char = '\x07';

/// The end of a pipe that a service writes to.
pub trait ServiceStream: Read + Handle {}
impl<Stream: Read + Handle> ServiceStream for Stream {}

pub struct OutputLine {
    pub service: ServiceId,
    pub text: String,
}

/// Runs until the stream ends, nobody listens, or `writers_gone` is set and everything
/// written before that has been read. The last case matters when a process that left the
/// group keeps the stream open. A full channel blocks the service instead of using memory.
pub fn forward_lines(
    mut stream: impl ServiceStream,
    service: ServiceId,
    lines: &SyncSender<OutputLine>,
    writers_gone: &AtomicBool,
) {
    let mut chunk = [0; CHUNK_BYTES];
    let mut splitter = LineSplitter::default();
    let mut late_bytes = 0;
    while late_bytes < MAX_LATE_BYTES {
        // Loaded before reading: an empty pipe is final only if the writers were gone already.
        let is_late = writers_gone.load(Ordering::Acquire);
        let timeout = if is_late { Duration::ZERO } else { POLL_INTERVAL };
        let count = match read_input(&mut stream, &mut chunk, timeout) {
            Input::Bytes(count) => count,
            Input::NothingYet if !is_late => continue,
            Input::NothingYet | Input::End => break,
        };
        if is_late {
            late_bytes += count;
        }
        for line in splitter.push(&chunk[..count]) {
            if lines.send(OutputLine { service, text: printable(&line) }).is_err() {
                return;
            }
        }
    }
    if let Some(line) = splitter.finish() {
        // Nobody listens any more if this fails, and the thread ends either way.
        let _ = lines.send(OutputLine { service, text: printable(&line) });
    }
}

enum Input {
    Bytes(usize),
    NothingYet,
    End,
}

/// Whether a read would return at once.
enum Readiness {
    /// There is data, or the end of the stream.
    Ready,
    NothingYet,
    Broken,
}

fn read_input(stream: &mut impl ServiceStream, chunk: &mut [u8], timeout: Duration) -> Input {
    loop {
        match wait_for_input(stream, timeout) {
            Readiness::Ready => {}
            Readiness::NothingYet => return Input::NothingYet,
            Readiness::Broken => return Input::End,
        }
        match stream.read(chunk) {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return Input::End,
            Ok(count) => return Input::Bytes(count),
        }
    }
}

/// Cuts a byte stream into lines without their line ending.
#[derive(Default)]
struct LineSplitter {
    unfinished: Vec<u8>,
}

impl LineSplitter {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for byte in bytes {
            if *byte == b'\n' {
                lines.push(self.take(self.unfinished.len()));
                continue;
            }
            self.unfinished.push(*byte);
            if self.unfinished.len() == MAX_LINE_BYTES {
                lines.push(self.take(end_of_complete_chars(&self.unfinished)));
            }
        }
        lines
    }

    fn finish(mut self) -> Option<String> {
        if self.unfinished.is_empty() { None } else { Some(self.take(self.unfinished.len())) }
    }

    fn take(&mut self, end: usize) -> String {
        let rest = self.unfinished.split_off(end);
        let line = std::mem::replace(&mut self.unfinished, rest);
        String::from_utf8_lossy(&line).into_owned()
    }
}

/// Leaves out a character at the end whose remaining bytes have not arrived yet.
fn end_of_complete_chars(bytes: &[u8]) -> usize {
    let tail_start = bytes.len().saturating_sub(MAX_CHAR_BYTES);
    let last_char_start = (tail_start..bytes.len()).rev().find(|index| !is_continuation(bytes[*index]));
    match last_char_start {
        Some(start) if is_unfinished_char(&bytes[start..]) => start,
        _ => bytes.len(),
    }
}

fn is_continuation(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}

fn is_unfinished_char(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_err_and(|error| error.error_len().is_none())
}

/// Removes escape sequences and control characters that would corrupt the screen.
fn printable(line: &str) -> String {
    let line = line.trim_end_matches(['\n', '\r']);
    let last_overwrite = line.rsplit('\r').next().unwrap_or(line);
    let mut text = String::with_capacity(last_overwrite.len());
    let mut chars = last_overwrite.chars();
    while let Some(c) = chars.next() {
        match c {
            ESCAPE => skip_escape_sequence(&mut chars),
            '\t' => text.push_str(TAB),
            c if c.is_control() => {}
            c => text.push(c),
        }
    }
    text
}

fn skip_escape_sequence(chars: &mut std::str::Chars<'_>) {
    match chars.next() {
        Some('[') => {
            chars.find(|c| ('@'..='~').contains(c));
        }
        Some(']') => skip_operating_system_command(chars),
        Some('(' | ')') => {
            chars.next();
        }
        _ => {}
    }
}

/// Such a command (a title or a link) ends with a bell or with `ESC \`.
fn skip_operating_system_command(chars: &mut std::str::Chars<'_>) {
    if chars.find(|c| matches!(*c, BELL | ESCAPE)) == Some(ESCAPE) {
        chars.next();
    }
}
