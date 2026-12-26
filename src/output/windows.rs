//! Waits for the output of a service by looking into the pipe, because Windows has no `poll` for pipes.

use std::os::windows::io::{AsHandle, AsRawHandle};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Pipes::PeekNamedPipe;

use super::Readiness;

pub use std::os::windows::io::AsHandle as Handle;

const LOOK_INTERVAL: Duration = Duration::from_millis(20);

pub fn wait_for_input(stream: &impl AsHandle, timeout: Duration) -> Readiness {
    let deadline = Instant::now() + timeout;
    loop {
        match available_bytes(stream) {
            // Every writer is gone and everything has been read.
            None => return Readiness::Broken,
            Some(0) if Instant::now() >= deadline => return Readiness::NothingYet,
            Some(0) => thread::sleep(LOOK_INTERVAL.min(timeout)),
            Some(_) => return Readiness::Ready,
        }
    }
}

fn available_bytes(stream: &impl AsHandle) -> Option<u32> {
    let mut available = 0;
    // SAFETY: the handle stays open during the call. Pointers that may be null ask for nothing.
    let result = unsafe {
        PeekNamedPipe(
            stream.as_handle().as_raw_handle(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            &mut available,
            ptr::null_mut(),
        )
    };
    (result != 0).then_some(available)
}
