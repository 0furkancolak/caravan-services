use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::core::BOOL;

use crate::watcher::Watcher;

const HANDLED: BOOL = 1;

/// Windows calls the handler without any value of ours.
static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Remembers what the console has asked for until the main loop looks.
pub struct Signals {
    config_watcher: Option<Watcher>,
}

impl Signals {
    pub fn register() -> io::Result<Self> {
        // SAFETY: the handler is a function that lives as long as the program.
        if unsafe { SetConsoleCtrlHandler(Some(request_stop), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { config_watcher: None })
    }

    /// Windows has no signal that could ask for a reload, so a changed file does.
    pub fn reload_after_change_of(self, config_path: PathBuf) -> io::Result<Self> {
        Ok(Self { config_watcher: Some(Watcher::start(vec![config_path])?) })
    }

    pub fn take_stop(&self) -> bool {
        STOP_REQUESTED.swap(false, Ordering::Relaxed)
    }

    pub fn take_reload(&self) -> bool {
        self.config_watcher.as_ref().is_some_and(Watcher::take_change)
    }
}

/// Windows calls this on a thread of its own. After the console was closed it ends the program as soon
/// as this returns, so it waits until the services have stopped and the program has ended itself.
unsafe extern "system" fn request_stop(event: u32) -> BOOL {
    STOP_REQUESTED.store(true, Ordering::Relaxed);
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        loop {
            thread::park();
        }
    }
    HANDLED
}
