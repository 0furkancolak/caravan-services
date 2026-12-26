//! `cmd` and job objects.

use std::collections::BTreeMap;
use std::io;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use super::job::Job;
use crate::console;

/// The jobs by the id of their first process, for the thread that measures them.
static JOBS: Mutex<BTreeMap<u32, Arc<Job>>> = Mutex::new(BTreeMap::new());

pub fn find_job(leader: u32) -> Option<Arc<Job>> {
    jobs().get(&leader).cloned()
}

fn jobs() -> MutexGuard<'static, BTreeMap<u32, Arc<Job>>> {
    JOBS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(test))]
pub fn shell(text: &str) -> io::Result<Command> {
    use std::os::windows::process::CommandExt;

    let text = text.trim();
    if text.contains(['\r', '\n']) {
        let problem = "on Windows a command must be a single line, because cmd ignores the others";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, problem));
    }
    let mut command = Command::new("cmd.exe");
    // With /s, cmd removes the outer quotes and leaves everything between them as it is.
    command.args(["/d", "/s", "/c"]).raw_arg(format!("\"{text}\""));
    Ok(command)
}

/// The unit tests describe their services for the shell that Git for Windows brings along. Without a
/// terminal it does not notice Ctrl+C, so these services end at their stop timeout.
/// `tests/windows.rs` runs the real program with `cmd`.
#[cfg(test)]
pub fn shell(text: &str) -> io::Result<Command> {
    let mut command = Command::new("sh");
    command.args(["-c", text]);
    Ok(command)
}

/// A process and everything it starts, with a hidden console of their own.
pub struct ProcessGroup {
    leader: u32,
    job: Arc<Job>,
}

impl ProcessGroup {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        console::accept_ctrl_c()?;
        let (job, child) = Job::spawn(command, CREATE_NO_WINDOW)?;
        let group = Self { leader: child.id(), job: Arc::new(job) };
        jobs().insert(group.leader, Arc::clone(&group.job));
        Ok((child, group))
    }

    pub fn is_empty(&self) -> bool {
        self.job.process_ids().is_ok_and(|processes| processes.is_empty())
    }

    /// Presses Ctrl+C in the console of the service. What has no console cannot be asked and ends
    /// at once.
    pub fn ask_to_stop(&self) {
        let processes = self.job.process_ids().unwrap_or_default();
        if !processes.is_empty() && console::ask_to_stop(&processes).is_err() {
            self.kill();
        }
    }

    pub fn kill(&self) {
        // Failure leaves processes behind, which `is_empty` notices.
        let _ = self.job.kill();
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        let mut jobs = jobs();
        // Windows may already have given the number to the first process of another job.
        if jobs.get(&self.leader).is_some_and(|job| Arc::ptr_eq(job, &self.job)) {
            jobs.remove(&self.leader);
        }
    }
}
