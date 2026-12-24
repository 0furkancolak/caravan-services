use std::collections::VecDeque;

use crate::supervisor::LogSource;

/// Together with the line length limit this bounds the memory of each service.
pub const MAX_LINES: usize = 2000;
const COLUMN_STEP: u16 = 16;

pub struct LogLine {
    pub source: LogSource,
    pub text: String,
}

/// The kept lines of one service and the part of them that is on the screen.
#[derive(Default)]
pub struct LogView {
    lines: VecDeque<LogLine>,
    /// Lines hidden below the visible part. Zero follows the end.
    hidden_below: usize,
    column: u16,
    height: usize,
}

impl LogView {
    pub fn push(&mut self, source: LogSource, text: String) {
        if self.lines.len() == MAX_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(LogLine { source, text });
        if self.hidden_below > 0 {
            self.hidden_below = (self.hidden_below + 1).min(self.max_hidden_below());
        }
    }

    /// The height is also the page size for scrolling.
    pub fn set_height(&mut self, height: usize) {
        self.height = height;
        self.hidden_below = self.hidden_below.min(self.max_hidden_below());
    }

    pub fn visible(&self) -> impl Iterator<Item = &LogLine> {
        let end = self.lines.len() - self.hidden_below;
        self.lines.range(end.saturating_sub(self.height)..end)
    }

    /// Keeps the end of the longest visible line on the screen.
    pub fn limit_column(&mut self, max_column: u16) {
        self.column = self.column.min(max_column);
    }

    pub fn is_scrolled(&self) -> bool {
        self.hidden_below > 0 || self.column > 0
    }

    pub fn column(&self) -> u16 {
        self.column
    }

    pub fn scroll_up(&mut self) {
        self.hidden_below = (self.hidden_below + self.height).min(self.max_hidden_below());
    }

    pub fn scroll_down(&mut self) {
        self.hidden_below = self.hidden_below.saturating_sub(self.height);
    }

    pub fn scroll_left(&mut self) {
        self.column = self.column.saturating_sub(COLUMN_STEP);
    }

    pub fn scroll_right(&mut self) {
        self.column = self.column.saturating_add(COLUMN_STEP);
    }

    pub fn follow_end(&mut self) {
        self.hidden_below = 0;
        self.column = 0;
    }

    fn max_hidden_below(&self) -> usize {
        self.lines.len().saturating_sub(self.height)
    }
}
