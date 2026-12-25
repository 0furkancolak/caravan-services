//! Output for pipes and CI: one line per log entry, stops at the first failure.

use std::io::{self, Write};
use std::thread;
use std::time::Instant;

use crate::log_buffer::LogLine;
use crate::session::Session;
use crate::signals::Signals;
use crate::supervisor::{LogSource, OUTPUT_QUEUE_LINES, TICK_INTERVAL};

#[cfg(test)]
mod tests;

/// Cyan, green, yellow, blue and magenta. Red is left out, because it looks like an error.
const NAME_COLORS: [u8; 5] = [36, 32, 33, 34, 35];
const COLOR_END: &str = "\x1b[0m";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    On,
    Off,
}

pub fn run(session: &mut Session, signals: &Signals, colors: Colors, out: &mut impl Write) -> io::Result<()> {
    match run_loop(session, signals, colors, out) {
        // The reader has seen enough, as in `| head`. The caller still stops the services.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn run_loop(
    session: &mut Session,
    signals: &Signals,
    colors: Colors,
    out: &mut impl Write,
) -> io::Result<()> {
    loop {
        let now = Instant::now();
        if signals.take_stop() {
            session.stop_or_kill(now);
        }
        if signals.take_reload() {
            session.reload(now);
        }
        let lines = session.tick(now);
        let width = name_width(session);
        if let Some(notice) = session.take_notice() {
            writeln!(out, "{:width$} | -- {}", "", notice.text)?;
        }
        for line in &lines {
            let position = session.services().iter().position(|service| service.name() == &*line.service);
            writeln!(out, "{}", format_line(line, position.filter(|_| colors == Colors::On), width))?;
        }
        out.flush()?;
        if session.is_idle() {
            return Ok(());
        }
        if session.has_failed_service() {
            session.begin_shutdown();
        }
        if lines.len() < OUTPUT_QUEUE_LINES {
            thread::sleep(TICK_INTERVAL);
        }
    }
}

fn name_width(session: &Session) -> usize {
    session.services().iter().map(|service| service.name().len()).max().unwrap_or_default()
}

/// With a color position, the name gets the color that belongs to it.
fn format_line(line: &LogLine, color_position: Option<usize>, width: usize) -> String {
    let marker = match line.source {
        LogSource::Service => "",
        LogSource::Supervisor => "-- ",
    };
    let name = format!("{:width$}", line.service);
    let name = match color_position {
        Some(position) => {
            let color = NAME_COLORS[position % NAME_COLORS.len()];
            format!("\x1b[{color}m{name}{COLOR_END}")
        }
        None => name,
    };
    format!("{name} | {marker}{}", line.text)
}
