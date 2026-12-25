//! The interactive screen: service list on the left, logs of the selected service on the right.

use std::collections::BTreeMap;
use std::io;
use std::mem::ManuallyDrop;
use std::time::Instant;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::session::{LogChoice, Session};
use crate::signals::Signals;
use crate::supervisor::{Service, ServiceId, TICK_INTERVAL};
use input::Input;
use log_view::LogView;

mod input;
mod log_view;
#[cfg(test)]
mod tests;
mod view;

struct App {
    selected: ServiceId,
    scope: LogScope,
    views: BTreeMap<LogChoice, LogView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogScope {
    Selected,
    All,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    SelectPrevious,
    SelectNext,
    Restart,
    RestartWithDependents,
    StopOrStart,
    Reload,
    ShowAll,
    ShowHistory,
    OpenInBrowser,
    ScrollUp,
    ScrollDown,
    ScrollLeft,
    ScrollRight,
    FollowEnd,
    Quit,
}

pub fn run(session: &mut Session, signals: &Signals) -> io::Result<()> {
    let mut terminal = match ratatui::try_init() {
        // Dropping a terminal whose window is closed panics twice and aborts the program,
        // which would leave the services running. The cursor is restored below instead.
        Ok(terminal) => ManuallyDrop::new(terminal),
        Err(error) => {
            let _ = ratatui::try_restore();
            return Err(error);
        }
    };
    let result = run_loop(&mut terminal, session, signals);
    let cursor = terminal.show_cursor();
    result.and(cursor).and(ratatui::try_restore())
}

fn run_loop(terminal: &mut DefaultTerminal, session: &mut Session, signals: &Signals) -> io::Result<()> {
    let input = Input::start()?;
    let mut app = App::new(session);
    loop {
        session.tick(Instant::now());
        if session.is_finished() {
            return Ok(());
        }
        app.keep_selection_valid(session);
        terminal.draw(|frame| view::draw(frame, session, &mut app))?;
        if let Some(Event::Key(key)) = input.next_event(TICK_INTERVAL)?
            && let Some(action) = action_for(key)
        {
            app.apply(action, session, Instant::now());
        }
        if signals.take_stop() {
            session.stop_or_kill(Instant::now());
        }
        if signals.take_reload() {
            session.reload(Instant::now());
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
        KeyCode::Char('s') => Some(Action::StopOrStart),
        KeyCode::Char('R') => Some(Action::Reload),
        KeyCode::Char('D') => Some(Action::RestartWithDependents),
        KeyCode::Char('a') => Some(Action::ShowAll),
        KeyCode::Char('h') => Some(Action::ShowHistory),
        KeyCode::Char('o') => Some(Action::OpenInBrowser),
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
    fn new(session: &Session) -> Self {
        // A valid config has at least one service.
        let selected = session.services().first().map_or(ServiceId(0), Service::id);
        Self { selected, scope: LogScope::Selected, views: BTreeMap::new() }
    }

    fn log_choice(&self) -> LogChoice {
        match self.scope {
            LogScope::Selected => LogChoice::Service(self.selected),
            LogScope::All => LogChoice::All,
            LogScope::History => LogChoice::History,
        }
    }

    /// A reload can remove the selected service.
    fn keep_selection_valid(&mut self, session: &Session) {
        if session.service(self.selected).is_none()
            && let Some(first) = session.services().first()
        {
            self.selected = first.id();
        }
        self.views.retain(|choice, _| session.log(*choice).is_some());
    }

    fn apply(&mut self, action: Action, session: &mut Session, now: Instant) {
        session.dismiss_notice();
        match action {
            Action::SelectPrevious => self.move_selection(session, |position| position.saturating_sub(1)),
            Action::SelectNext => self.move_selection(session, |position| position + 1),
            Action::Restart => session.restart(self.selected, now),
            Action::StopOrStart => session.toggle(self.selected, now),
            Action::Reload => session.reload(now),
            Action::RestartWithDependents => session.restart_with_dependents(self.selected, now),
            Action::OpenInBrowser => session.open_in_browser(self.selected),
            Action::ShowAll => self.toggle_scope(LogScope::All),
            Action::ShowHistory => self.toggle_scope(LogScope::History),
            Action::Quit => session.stop_or_kill(now),
            _ => self.scroll(action, session),
        }
    }

    fn move_selection(&mut self, session: &Session, step: impl Fn(usize) -> usize) {
        let services = session.services();
        let position = services.iter().position(|service| service.id() == self.selected).unwrap_or(0);
        if let Some(service) = services.get(step(position)) {
            self.selected = service.id();
        }
    }

    /// The second press of the same key goes back to the selected service.
    fn toggle_scope(&mut self, scope: LogScope) {
        self.scope = if self.scope == scope { LogScope::Selected } else { scope };
    }

    fn scroll(&mut self, action: Action, session: &Session) {
        let choice = self.log_choice();
        let Some(log) = session.log(choice) else { return };
        let view = self.views.entry(choice).or_default();
        match action {
            Action::ScrollUp => view.scroll_up(log),
            Action::ScrollDown => view.scroll_down(log),
            Action::ScrollLeft => view.scroll_left(),
            Action::ScrollRight => view.scroll_right(),
            Action::FollowEnd => view.follow_end(),
            _ => {}
        }
    }
}
