//! Turns the raw output of a service into bounded, printable lines.

use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::SyncSender;

#[cfg(test)]
mod tests;

/// Longer lines are split, so one line cannot grow without limit.
const MAX_LINE_BYTES: u64 = 4096;
const TAB: &str = "    ";
const ESCAPE: char = '\x1b';
const BELL: char = '\x07';

pub struct OutputLine {
    pub service: usize,
    pub text: String,
}

/// Runs until the stream ends or nobody listens. A full channel blocks the service, not the memory.
pub fn forward_lines(stream: impl Read, service: usize, lines: &SyncSender<OutputLine>) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.by_ref().take(MAX_LINE_BYTES).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let text = printable(&String::from_utf8_lossy(&line));
        if lines.send(OutputLine { service, text }).is_err() {
            return;
        }
    }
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
