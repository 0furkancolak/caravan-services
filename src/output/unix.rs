//! Waits for the output of a service with `poll`.

use std::os::fd::AsFd;
use std::time::Duration;

use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

use super::Readiness;

pub use std::os::fd::AsFd as Handle;

pub fn wait_for_input(stream: &impl AsFd, timeout: Duration) -> Readiness {
    let timeout = PollTimeout::try_from(timeout).unwrap_or(PollTimeout::MAX);
    loop {
        match poll(&mut [PollFd::new(stream.as_fd(), PollFlags::POLLIN)], timeout) {
            Err(Errno::EINTR) => {}
            Err(_) => return Readiness::Broken,
            Ok(0) => return Readiness::NothingYet,
            Ok(_) => return Readiness::Ready,
        }
    }
}
