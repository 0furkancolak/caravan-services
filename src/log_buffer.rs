use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crate::supervisor::LogSource;

/// Together with the line length limit this bounds the memory of each log.
pub const MAX_LINES: usize = 2000;

#[derive(Debug, Clone)]
pub struct LogLine {
    pub at: Instant,
    pub service: Arc<str>,
    pub source: LogSource,
    pub text: Arc<str>,
}

/// The newest lines of one log. Every line keeps its number when older ones are dropped.
#[derive(Default)]
pub struct LogBuffer {
    lines: VecDeque<LogLine>,
    first_number: u64,
}

impl LogBuffer {
    pub fn push(&mut self, line: LogLine) {
        if self.lines.len() == MAX_LINES {
            self.lines.pop_front();
            self.first_number += 1;
        }
        self.lines.push_back(line);
    }

    pub fn lines(&self) -> &VecDeque<LogLine> {
        &self.lines
    }

    pub fn first_number(&self) -> u64 {
        self.first_number
    }
}
