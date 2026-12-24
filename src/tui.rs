//! The interactive screen: service list on the left, logs of the selected service on the right.

use std::io;
use std::mem::ManuallyDrop;
use std::time::Instant;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::config::ConfigSource;
use crate::signals::StopSignals;
use crate::supervisor::{LogSource, Supervisor, TICK_INTERVAL};
use input::Input;
use log_view::LogView;

mod input;
mod log_view;
#[cfg(test)]
mod tests;
mod view;

/// Short lines, so that they fit beside a wide list on a narrow terminal.
const CONFIG_CHANGED: [&str; 3] =
    ["config file has changed", "old one is still in use", "quit and start to reload"];

struct App {
    selected: usize,
    /// One per service, in the same order as the supervisor.
    logs: Vec<LogView>,
    config: ConfigSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    SelectPrevious,
    SelectNext,
    Restart,
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
    FollowEnd,
    Quit,
}

pub fn run(supervisor: &mut Supervisor, signals: &StopSignals, config: ConfigSource) -> io::Result<()> {
    let mut terminal = match ratatui::try_init() {
        // Dropping a terminal whose window is closed panics twice and aborts the program,
        // which would leave the services running. The cursor is restored below instead.
        Ok(terminal) => ManuallyDrop::new(terminal),
        Err(error) => {
            let _ = ratatui::try_restore();
            return Err(error);
        }
    };
    let result = run_loop(&mut terminal, supervisor, signals, config);
    let cursor = terminal.show_cursor();
    result.and(cursor).and(ratatui::try_restore())
}

fn run_loop(
    terminal: &mut DefaultTerminal,
    supervisor: &mut Supervisor,
    signals: &StopSignals,
    config: ConfigSource,
) -> io::Result<()> {
    let input = Input::start()?;
    let mut app = App::new(supervisor.services().len(), config);
    loop {
        app.advance(supervisor, Instant::now());
        if supervisor.is_shutting_down() && supervisor.is_idle() {
            return Ok(());
        }
        terminal.draw(|frame| view::draw(frame, supervisor, &mut app))?;
        if let Some(Event::Key(key)) = input.next_event(TICK_INTERVAL)?
            && let Some(action) = action_for(key)
        {
            app.apply(action, supervisor, Instant::now());
        }
        if signals.take() {
            supervisor.stop_or_kill(Instant::now());
        }
    }
}

fn action_for(key: KeyEvent) -> Option<Action> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    match key.code {
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Some(Action::Quit),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Restart),
        KeyCode::Up | KeyCode::Char('k') => Some(Action::SelectPrevious),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::SelectNext),
        KeyCode::PageUp => Some(Action::ScrollUp),
        KeyCode::PageDown => Some(Action::ScrollDown),
        KeyCode::Left => Some(Action::ScrollLeft),
        KeyCode::Right => Some(Action::ScrollRight),
        KeyCode::End => Some(Action::FollowEnd),
        _ => None,
    }
}

impl App {
    fn new(service_count: usize, config: ConfigSource) -> Self {
        let logs = (0..service_count).map(|_| LogView::default()).collect();
        Self { selected: 0, logs, config }
    }

    fn advance(&mut self, supervisor: &mut Supervisor, now: Instant) {
        for entry in supervisor.tick(now) {
            self.logs[entry.service].push(entry.source, entry.text);
        }
    }

    fn restart_selected(&mut self, supervisor: &mut Supervisor, now: Instant) {
        if supervisor.is_shutting_down() {
            return;
        }
        if self.config.has_changed() {
            for text in CONFIG_CHANGED {
                self.logs[self.selected].push(LogSource::Supervisor, text.to_string());
            }
        }
        supervisor.restart(self.selected, now);
    }

    fn apply(&mut self, action: Action, supervisor: &mut Supervisor, now: Instant) {
        let log = &mut self.logs[self.selected];
        match action {
            Action::SelectPrevious => self.selected = self.selected.saturating_sub(1),
            Action::SelectNext => self.selected = (self.selected + 1).min(self.logs.len() - 1),
            Action::Restart => self.restart_selected(supervisor, now),
            Action::ScrollUp => log.scroll_up(),
            Action::ScrollDown => log.scroll_down(),
            Action::ScrollLeft => log.scroll_left(),
            Action::ScrollRight => log.scroll_right(),
            Action::FollowEnd => log.follow_end(),
            Action::Quit => supervisor.stop_or_kill(now),
        }
    }
}
