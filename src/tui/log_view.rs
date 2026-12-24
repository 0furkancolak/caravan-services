use std::ops::Range;

use crate::log_buffer::{LogBuffer, LogLine};

const COLUMN_STEP: u16 = 16;

/// The part of a log that is on the screen.
#[derive(Default)]
pub struct LogView {
    /// The number of the first line below the visible part. Nothing follows the end.
    end: Option<u64>,
    column: u16,
    height: usize,
}

impl LogView {
    /// The height is also the page size for scrolling.
    pub fn set_height(&mut self, height: usize) {
        self.height = height;
    }

    pub fn visible<'a>(&self, log: &'a LogBuffer) -> impl Iterator<Item = &'a LogLine> + use<'a> {
        log.lines().range(self.visible_range(log))
    }

    /// Keeps the end of the longest visible line on the screen.
    pub fn limit_column(&mut self, max_column: u16) {
        self.column = self.column.min(max_column);
    }

    pub fn is_scrolled(&self) -> bool {
        self.end.is_some() || self.column > 0
    }

    pub fn column(&self) -> u16 {
        self.column
    }

    pub fn scroll_up(&mut self, log: &LogBuffer) {
        let end = self.visible_range(log).end.saturating_sub(self.height);
        self.scroll_to(end.max(self.height), log);
    }

    pub fn scroll_down(&mut self, log: &LogBuffer) {
        self.scroll_to(self.visible_range(log).end + self.height, log);
    }

    pub fn scroll_left(&mut self) {
        self.column = self.column.saturating_sub(COLUMN_STEP);
    }

    pub fn scroll_right(&mut self) {
        self.column = self.column.saturating_add(COLUMN_STEP);
    }

    pub fn follow_end(&mut self) {
        self.end = None;
        self.column = 0;
    }

    fn scroll_to(&mut self, end: usize, log: &LogBuffer) {
        let reaches_the_end = end >= log.lines().len();
        self.end = if reaches_the_end { None } else { Some(log.first_number() + end as u64) };
    }

    /// Old lines may have been dropped since the last scroll, so the end is checked again.
    fn visible_range(&self, log: &LogBuffer) -> Range<usize> {
        let count = log.lines().len();
        let end = match self.end {
            Some(end) => usize::try_from(end.saturating_sub(log.first_number())).unwrap_or(count),
            None => count,
        };
        let end = end.max(self.height).min(count);
        end.saturating_sub(self.height)..end
    }
}
