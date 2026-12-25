use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event};

const QUEUED_EVENTS: usize = 64;

/// Reads terminal events on a separate thread. When the terminal window is closed,
/// crossterm reads the end of the input forever and ignores its own timeout,
/// which must not keep the main loop from stopping the services.
pub struct Input {
    events: Receiver<Event>,
}

impl Input {
    pub fn start() -> io::Result<Self> {
        let (sender, events) = sync_channel(QUEUED_EVENTS);
        thread::Builder::new().name("terminal-input".to_string()).spawn(move || read_events(&sender))?;
        Ok(Self { events })
    }

    pub fn next_event(&self, timeout: Duration) -> io::Result<Option<Event>> {
        match self.events.recv_timeout(timeout) {
            Ok(event) => Ok(Some(event)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::other("the keyboard cannot be read")),
        }
    }
}

fn read_events(sender: &SyncSender<Event>) {
    while let Ok(event) = event::read() {
        if sender.send(event).is_err() {
            return;
        }
    }
}
