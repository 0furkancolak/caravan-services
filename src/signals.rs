use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};

/// Remembers a request to stop until the main loop asks for it.
pub struct StopSignals {
    received: Arc<AtomicBool>,
}

impl StopSignals {
    pub fn register() -> io::Result<Self> {
        let received = Arc::new(AtomicBool::new(false));
        for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
            signal_hook::flag::register(signal, Arc::clone(&received))?;
        }
        Ok(Self { received })
    }

    pub fn take(&self) -> bool {
        self.received.swap(false, Ordering::Relaxed)
    }
}
