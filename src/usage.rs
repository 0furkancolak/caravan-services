//! Measures the CPU time and memory of each service, over its whole process group.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
/// The tests read its answers on Linux too.
#[cfg(any(all(test, unix), target_os = "macos"))]
mod ps;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use ps as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(test)]
mod tests;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(2);
/// Two minutes of samples.
pub const MAX_SAMPLES: usize = 60;
const MEGABYTE: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// 100 means one processor core is fully used.
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

impl Usage {
    pub fn describe(&self) -> String {
        format!("{:.0}% cpu, {} MB", self.cpu_percent, self.memory_bytes / MEGABYTE)
    }
}

/// The newest samples of one service, oldest first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageHistory {
    samples: VecDeque<Usage>,
}

impl UsageHistory {
    pub fn push(&mut self, usage: Usage) {
        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(usage);
    }

    #[cfg(feature = "gui")]
    pub fn samples(&self) -> impl Iterator<Item = &Usage> + Clone {
        self.samples.iter()
    }

    pub fn latest(&self) -> Option<Usage> {
        self.samples.back().copied()
    }
}

/// Samples on a thread of its own, because looking at every process takes a while.
/// Dropping the meter ends the thread.
pub struct UsageMeter {
    board: Arc<Mutex<Board>>,
    seen_round: u64,
    _alive: SyncSender<()>,
}

#[derive(Default)]
struct Board {
    /// The process groups to measure.
    groups: Vec<u32>,
    round: u64,
    usage: BTreeMap<u32, Usage>,
}

impl UsageMeter {
    pub fn start() -> io::Result<Self> {
        let board = Arc::new(Mutex::new(Board::default()));
        let (alive, is_dropped) = sync_channel(0);
        let thread_board = Arc::clone(&board);
        thread::Builder::new()
            .name("usage".to_string())
            .spawn(move || measure(&thread_board, &is_dropped))?;
        Ok(Self { board, seen_round: 0, _alive: alive })
    }

    /// Names the groups for the next round and returns the last one, if it is new.
    pub fn exchange(&mut self, groups: Vec<u32>) -> Option<BTreeMap<u32, Usage>> {
        let mut board = lock(&self.board);
        board.groups = groups;
        if board.round == self.seen_round {
            return None;
        }
        self.seen_round = board.round;
        Some(board.usage.clone())
    }
}

fn measure(board: &Mutex<Board>, is_dropped: &Receiver<()>) {
    let mut sampler = platform::Sampler::new();
    while is_dropped.recv_timeout(SAMPLE_INTERVAL) == Err(RecvTimeoutError::Timeout) {
        let groups = lock(board).groups.clone();
        let usage = sampler.sample(&groups);
        let mut board = lock(board);
        board.usage = usage;
        board.round += 1;
    }
}

fn lock(board: &Mutex<Board>) -> MutexGuard<'_, Board> {
    board.lock().unwrap_or_else(PoisonError::into_inner)
}
