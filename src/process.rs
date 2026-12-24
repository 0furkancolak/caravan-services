//! One service process and everything it starts, handled as a process group.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::SyncSender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

use crate::config::ServiceSpec;
use crate::output::{OutputLine, forward_lines};

#[cfg(test)]
mod tests;

/// How long a killed group may take to disappear before it is reported as a survivor.
/// Orphans count until init collects them, which can take seconds inside a container.
const KILL_TIMEOUT: Duration = Duration::from_secs(5);
/// A process that left the group can hold the output open, so the wait for the last lines is limited.
const OUTPUT_TIMEOUT: Duration = Duration::from_millis(500);
const DROP_POLL_INTERVAL: Duration = Duration::from_millis(10);

pub struct ServiceProcess {
    child: Child,
    group: Pid,
    stop_timeout: Duration,
    exit_status: Option<ExitStatus>,
    stop: StopPhase,
    /// Set once the group is empty. Its id may then be reused, so it must not be signalled again.
    group_gone_at: Option<Instant>,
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
    pub fn spawn(spec: &ServiceSpec, service: usize, output: &SyncSender<OutputLine>) -> io::Result<Self> {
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
            group_gone_at: None,
            output_readers: Vec::new(),
        };
        process.read_output(service, output)?;
        Ok(process)
    }

    pub fn id(&self) -> u32 {
        self.child.id()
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
        self.observe_exit(now);
        if let (Some(status), Some(gone_at)) = (self.exit_status, self.group_gone_at) {
            return self.finish_output(status, gone_at, now);
        }
        match self.stop {
            StopPhase::NotRequested if self.exit_status.is_some() => self.request_stop(now),
            StopPhase::Terminating { kill_at } if now >= kill_at => self.kill(now),
            StopPhase::Killed { give_up_at } if now >= give_up_at => return Progress::Survived,
            _ => {}
        }
        Progress::Alive
    }

    fn read_output(&mut self, service: usize, output: &SyncSender<OutputLine>) -> io::Result<()> {
        if let Some(stdout) = self.child.stdout.take() {
            self.output_readers.push(spawn_reader(stdout, service, output.clone())?);
        }
        if let Some(stderr) = self.child.stderr.take() {
            self.output_readers.push(spawn_reader(stderr, service, output.clone())?);
        }
        Ok(())
    }

    fn observe_exit(&mut self, now: Instant) {
        if self.exit_status.is_none() {
            // An error leaves the status unknown; the stop timeouts still end the wait.
            self.exit_status = self.child.try_wait().ok().flatten();
        }
        if self.exit_status.is_some() && self.group_gone_at.is_none() && self.group_is_empty() {
            self.group_gone_at = Some(now);
        }
    }

    fn group_is_empty(&self) -> bool {
        killpg(self.group, None) == Err(Errno::ESRCH)
    }

    fn finish_output(&self, status: ExitStatus, gone_at: Instant, now: Instant) -> Progress {
        let all_read = self.output_readers.iter().all(JoinHandle::is_finished);
        if all_read || now >= gone_at + OUTPUT_TIMEOUT { Progress::Finished(status) } else { Progress::Alive }
    }

    fn signal_group(&self, signal: Signal) {
        if self.group_gone_at.is_none() {
            // Failure means the group is already gone or not ours; `advance` finds out which.
            let _ = killpg(self.group, signal);
        }
    }
}

/// The last resort for errors and panics: nothing may outlive the program.
impl Drop for ServiceProcess {
    fn drop(&mut self) {
        let give_up_at = Instant::now() + KILL_TIMEOUT;
        self.observe_exit(Instant::now());
        self.signal_group(Signal::SIGKILL);
        while self.group_gone_at.is_none() && Instant::now() < give_up_at {
            thread::sleep(DROP_POLL_INTERVAL);
            self.observe_exit(Instant::now());
        }
    }
}

fn spawn_reader(
    stream: impl Read + Send + 'static,
    service: usize,
    output: SyncSender<OutputLine>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new().name("service-output".to_string()).spawn(move || {
        forward_lines(stream, service, &output);
    })
}
