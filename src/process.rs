//! One service process and everything it starts, handled as a process group.

use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

use crate::config::ServiceSpec;
use crate::output::{OutputLine, forward_lines};
use crate::supervisor::ServiceId;

#[cfg(test)]
mod tests;

/// How long a killed group may take to disappear before it is reported as a survivor.
/// Orphans count until init collects them, which can take seconds inside a container.
const KILL_TIMEOUT: Duration = Duration::from_secs(5);
const DROP_POLL_INTERVAL: Duration = Duration::from_millis(10);

pub struct ServiceProcess {
    child: Child,
    group: Pid,
    stop_timeout: Duration,
    exit_status: Option<ExitStatus>,
    stop: StopPhase,
    /// Set once the group is empty. Its id may then be reused, so it must not be signalled again.
    /// The readers share it to know when no more output is coming.
    group_gone: Arc<AtomicBool>,
    output_readers: Vec<JoinHandle<()>>,
}

#[derive(Clone, Copy)]
enum StopPhase {
    NotRequested,
    Terminating { kill_at: Instant },
    Killed { give_up_at: Instant },
}

pub enum Progress {
    Alive,
    /// The whole group is gone and its output has been read.
    Finished(ExitStatus),
    /// Some process of the group is still there after SIGKILL.
    Survived,
}

impl ServiceProcess {
    pub fn spawn(
        spec: &ServiceSpec,
        service: ServiceId,
        output: &SyncSender<OutputLine>,
    ) -> io::Result<Self> {
        let child = Command::new("/bin/sh")
            .arg("-c")
            .arg(&spec.command)
            .current_dir(&spec.directory)
            .envs(&spec.environment)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?;
        let group = Pid::from_raw(child.id().cast_signed());
        let mut process = Self {
            child,
            group,
            stop_timeout: spec.stop_timeout,
            exit_status: None,
            stop: StopPhase::NotRequested,
            group_gone: Arc::new(AtomicBool::new(false)),
            output_readers: Vec::new(),
        };
        process.read_output(service, output)?;
        Ok(process)
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// The main process has ended, but its children or its last output may remain.
    pub fn has_exited(&self) -> bool {
        self.exit_status.is_some()
    }

    /// Asks the whole group to end; `advance` kills it when the stop timeout is over.
    pub fn request_stop(&mut self, now: Instant) {
        if matches!(self.stop, StopPhase::NotRequested) {
            self.signal_group(Signal::SIGTERM);
            self.stop = StopPhase::Terminating { kill_at: now + self.stop_timeout };
        }
    }

    pub fn kill(&mut self, now: Instant) {
        if !matches!(self.stop, StopPhase::Killed { .. }) {
            self.signal_group(Signal::SIGKILL);
            self.stop = StopPhase::Killed { give_up_at: now + KILL_TIMEOUT };
        }
    }

    /// Moves the process towards its end without blocking. Call it repeatedly.
    pub fn advance(&mut self, now: Instant) -> Progress {
        self.observe_exit();
        if let Some(status) = self.exit_status.filter(|_| self.group_is_gone()) {
            let all_read = self.output_readers.iter().all(JoinHandle::is_finished);
            return if all_read { Progress::Finished(status) } else { Progress::Alive };
        }
        match self.stop {
            StopPhase::NotRequested if self.exit_status.is_some() => self.request_stop(now),
            StopPhase::Terminating { kill_at } if now >= kill_at => self.kill(now),
            StopPhase::Killed { give_up_at } if now >= give_up_at => return Progress::Survived,
            _ => {}
        }
        Progress::Alive
    }

    fn read_output(&mut self, service: ServiceId, output: &SyncSender<OutputLine>) -> io::Result<()> {
        if let Some(stdout) = self.child.stdout.take() {
            let reader = self.spawn_reader(stdout, service, output)?;
            self.output_readers.push(reader);
        }
        if let Some(stderr) = self.child.stderr.take() {
            let reader = self.spawn_reader(stderr, service, output)?;
            self.output_readers.push(reader);
        }
        Ok(())
    }

    fn spawn_reader(
        &self,
        stream: impl Read + AsFd + Send + 'static,
        service: ServiceId,
        output: &SyncSender<OutputLine>,
    ) -> io::Result<JoinHandle<()>> {
        let output = output.clone();
        let writers_gone = Arc::clone(&self.group_gone);
        thread::Builder::new().name("service-output".to_string()).spawn(move || {
            forward_lines(stream, service, &output, &writers_gone);
        })
    }

    fn observe_exit(&mut self) {
        if self.exit_status.is_none() {
            // An error leaves the status unknown; the stop timeouts still end the wait.
            self.exit_status = self.child.try_wait().ok().flatten();
        }
        if self.exit_status.is_some() && !self.group_is_gone() && self.group_is_empty() {
            self.group_gone.store(true, Ordering::Release);
        }
    }

    fn group_is_empty(&self) -> bool {
        killpg(self.group, None) == Err(Errno::ESRCH)
    }

    fn group_is_gone(&self) -> bool {
        self.group_gone.load(Ordering::Acquire)
    }

    fn signal_group(&self, signal: Signal) {
        if !self.group_is_gone() {
            // Failure means the group is already gone or not ours; `advance` finds out which.
            let _ = killpg(self.group, signal);
        }
    }
}

/// The last resort for errors and panics: nothing may outlive the program.
impl Drop for ServiceProcess {
    fn drop(&mut self) {
        let give_up_at = Instant::now() + KILL_TIMEOUT;
        self.observe_exit();
        self.signal_group(Signal::SIGKILL);
        while !self.group_is_gone() && Instant::now() < give_up_at {
            thread::sleep(DROP_POLL_INTERVAL);
            self.observe_exit();
        }
    }
}
