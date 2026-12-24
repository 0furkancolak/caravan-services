use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use tempfile::TempDir;

pub const TEST_TIMEOUT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// A temporary directory with a config file. Services write their process ids next to it.
pub struct Project {
    directory: TempDir,
}

impl Project {
    pub fn new(config: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("caravan-services.toml"), config).unwrap();
        Self { directory }
    }

    pub fn path(&self) -> &Path {
        self.directory.path()
    }

    /// Waits until the file holds at least `count` process ids.
    pub fn wait_for_ids(&self, file: &str, count: usize) -> Vec<Pid> {
        let path = self.path().join(file);
        wait_until(&format!("{count} ids in {file}"), || read_ids(&path).len() >= count);
        read_ids(&path)
    }
}

fn read_ids(path: &PathBuf) -> Vec<Pid> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let complete_lines = text.split_inclusive('\n').filter(|line| line.ends_with('\n'));
    complete_lines.map(|line| Pid::from_raw(line.trim().parse().unwrap())).collect()
}

pub fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < TEST_TIMEOUT, "timed out waiting for {what}");
        thread::sleep(POLL_INTERVAL);
    }
}

pub fn wait_for_exit(child: &mut Child) -> ExitStatus {
    let mut status = None;
    wait_until("the program to exit", || {
        status = child.try_wait().unwrap();
        status.is_some()
    });
    status.unwrap()
}

pub fn send(child: &Child, signal: Signal) {
    kill(Pid::from_raw(child.id().cast_signed()), signal).unwrap();
}

pub fn assert_all_gone(ids: &[Pid]) {
    for id in ids {
        assert_eq!(kill(*id, None), Err(Errno::ESRCH), "process {id} was left behind");
    }
}
