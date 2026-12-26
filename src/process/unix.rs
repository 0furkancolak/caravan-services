//! `/bin/sh` and process groups.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

pub fn shell(text: &str) -> io::Result<Command> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", text]);
    Ok(command)
}

/// A process and everything it starts.
pub struct ProcessGroup(Pid);

impl ProcessGroup {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let child = command.process_group(0).spawn()?;
        let group = Pid::from_raw(child.id().cast_signed());
        Ok((child, Self(group)))
    }

    pub fn is_empty(&self) -> bool {
        killpg(self.0, None) == Err(Errno::ESRCH)
    }

    pub fn ask_to_stop(&self) {
        self.signal(Signal::SIGTERM);
    }

    pub fn kill(&self) {
        self.signal(Signal::SIGKILL);
    }

    fn signal(&self, signal: Signal) {
        // Failure means the group is already gone or not ours; `is_empty` finds out which.
        let _ = killpg(self.0, signal);
    }
}
