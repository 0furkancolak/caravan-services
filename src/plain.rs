//! Output for pipes and CI: one line per log entry, stops at the first failure.

use std::io::{self, Write};
use std::thread;
use std::time::Instant;

use crate::signals::StopSignals;
use crate::supervisor::{LogEntry, LogSource, OUTPUT_QUEUE_LINES, Supervisor, TICK_INTERVAL};

pub fn run(supervisor: &mut Supervisor, signals: &StopSignals, out: &mut impl Write) -> io::Result<()> {
    match run_loop(supervisor, signals, out) {
        // The reader has seen enough, as in `| head`. The caller still stops the services.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn run_loop(supervisor: &mut Supervisor, signals: &StopSignals, out: &mut impl Write) -> io::Result<()> {
    loop {
        let now = Instant::now();
        if signals.take() {
            supervisor.stop_or_kill(now);
        }
        let entries = supervisor.tick(now);
        for entry in &entries {
            write_entry(out, supervisor, entry)?;
        }
        out.flush()?;
        if supervisor.is_idle() {
            return Ok(());
        }
        if supervisor.has_failed_service() {
            supervisor.begin_shutdown();
        }
        if entries.len() < OUTPUT_QUEUE_LINES {
            thread::sleep(TICK_INTERVAL);
        }
    }
}

fn write_entry(out: &mut impl Write, supervisor: &Supervisor, entry: &LogEntry) -> io::Result<()> {
    let services = supervisor.services();
    let width = services.iter().map(|service| service.name().len()).max().unwrap_or_default();
    let name = services[entry.service].name();
    let marker = match entry.source {
        LogSource::Service => "",
        LogSource::Supervisor => "-- ",
    };
    writeln!(out, "{name:width$} | {marker}{}", entry.text)
}
