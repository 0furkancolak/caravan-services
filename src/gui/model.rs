//! What the window shows, worked out without any drawing.

use std::time::Instant;

use crate::log_buffer::{LogBuffer, LogLine};
use crate::session::{LogChoice, Notice, Session, format_uptime};
use crate::supervisor::{Service, ServiceId, ServiceState, Tone};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceRow {
    pub id: ServiceId,
    pub name: String,
    pub state: &'static str,
    pub tone: Tone,
    pub icon: StateIcon,
    /// Why the service has failed.
    pub problem: Option<String>,
    pub port: Option<u16>,
    pub uptime: Option<String>,
    pub process_id: Option<u32>,
    pub dependencies: Vec<String>,
    pub restart_count: u32,
    /// Decides between a stop and a start button.
    pub is_active: bool,
}

/// Tells the states apart without their color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateIcon {
    Running,
    Busy,
    Waiting,
    Finished,
    Failed,
    Degraded,
    Stopped,
}

pub struct Model {
    pub rows: Vec<ServiceRow>,
    pub lines: Vec<LogLine>,
    pub notice: Option<Notice>,
    /// The program is about to end.
    pub is_stopping: bool,
    takes_orders: bool,
    choice: LogChoice,
    query: String,
    /// While the user reads older lines, the log on the screen stands still.
    is_following: bool,
    shown: Option<ShownLog>,
}

/// Identifies the content of `lines`, to copy the log only when something is new.
#[derive(Debug, PartialEq, Eq)]
struct ShownLog {
    choice: LogChoice,
    query: String,
    next_number: u64,
}

impl Model {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            lines: Vec::new(),
            notice: None,
            is_stopping: false,
            takes_orders: true,
            choice: LogChoice::All,
            query: String::new(),
            is_following: true,
            shown: None,
        }
    }

    /// Returns whether the window has to be drawn again.
    pub fn refresh(&mut self, session: &Session, now: Instant) -> bool {
        let rows = session.services().iter().map(|service| row(service, now)).collect();
        let mut has_changed = replace(&mut self.rows, rows);
        has_changed |= replace(&mut self.notice, session.notice().cloned());
        has_changed |= replace(&mut self.is_stopping, session.is_shutting_down());
        has_changed |= replace(&mut self.takes_orders, session.takes_orders());
        if session.log(self.choice).is_none() {
            // A reload has removed the selected service.
            self.select(LogChoice::All);
        }
        if let Some(log) = session.log(self.choice) {
            has_changed |= self.refresh_lines(log);
        }
        has_changed
    }

    fn refresh_lines(&mut self, log: &LogBuffer) -> bool {
        let next_number = log.first_number() + log.lines().len() as u64;
        let latest = ShownLog { choice: self.choice, query: self.query.clone(), next_number };
        let is_same_view = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.choice == latest.choice && shown.query == latest.query);
        if is_same_view && (!self.is_following || self.shown.as_ref() == Some(&latest)) {
            return false;
        }
        let query = self.query.to_lowercase();
        self.lines = log.lines().iter().filter(|line| matches_query(line, &query)).cloned().collect();
        self.shown = Some(latest);
        true
    }

    /// While everything stops, buttons would have no effect.
    pub fn takes_orders(&self) -> bool {
        self.takes_orders
    }

    pub fn can_start_all(&self) -> bool {
        self.rows.iter().any(|row| matches!(row.icon, StateIcon::Stopped | StateIcon::Failed))
    }

    pub fn can_stop_all(&self) -> bool {
        self.rows.iter().any(|row| row.is_active)
    }

    pub fn running_count(&self) -> usize {
        self.rows.iter().filter(|row| row.tone == Tone::Good).count()
    }

    pub fn choice(&self) -> LogChoice {
        self.choice
    }

    pub fn selected_service(&self) -> Option<&ServiceRow> {
        let LogChoice::Service(id) = self.choice else { return None };
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn select(&mut self, choice: LogChoice) {
        self.choice = choice;
        self.is_following = true;
    }

    /// The combined log comes first in the list, then the services.
    pub fn select_previous(&mut self) {
        self.move_selection(|position| position.saturating_sub(1));
    }

    pub fn select_next(&mut self) {
        self.move_selection(|position| position + 1);
    }

    fn move_selection(&mut self, step: impl Fn(usize) -> usize) {
        let choice = self.choices().nth(step(self.selected_position()));
        if let Some(choice) = choice {
            self.select(choice);
        }
    }

    pub fn selected_position(&self) -> usize {
        self.choices().position(|choice| choice == self.choice).unwrap_or(0)
    }

    fn choices(&self) -> impl Iterator<Item = LogChoice> {
        let services = self.rows.iter().map(|row| LogChoice::Service(row.id));
        std::iter::once(LogChoice::All).chain(services)
    }

    pub fn search(&mut self, query: &str) {
        if self.query != query {
            self.query = query.to_string();
            self.is_following = true;
        }
    }

    pub fn is_searching(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn is_following(&self) -> bool {
        self.is_following
    }

    pub fn set_following(&mut self, is_following: bool) {
        self.is_following = is_following;
    }

    /// The width of the log is measured with this line.
    pub fn longest_line(&self) -> Option<usize> {
        let widths = self.lines.iter().enumerate();
        widths.max_by_key(|(_, line)| line.service.len() + line.text.len()).map(|(index, _)| index)
    }
}

fn replace<T: PartialEq>(current: &mut T, new: T) -> bool {
    let has_changed = *current != new;
    *current = new;
    has_changed
}

fn matches_query(line: &LogLine, lowercase_query: &str) -> bool {
    lowercase_query.is_empty() || line.text.to_lowercase().contains(lowercase_query)
}

fn row(service: &Service, now: Instant) -> ServiceRow {
    let state = service.state();
    ServiceRow {
        id: service.id(),
        name: service.name().to_string(),
        state: state.label(),
        tone: state.tone(),
        icon: state_icon(state),
        problem: state.problem().map(str::to_string),
        port: service.port(),
        uptime: service.uptime(now).map(format_uptime),
        process_id: service.process_id(),
        dependencies: service.dependencies().to_vec(),
        restart_count: service.restart_count(),
        is_active: service.is_active(),
    }
}

fn state_icon(state: &ServiceState) -> StateIcon {
    match state {
        ServiceState::Running => StateIcon::Running,
        ServiceState::Waiting => StateIcon::Waiting,
        ServiceState::Starting { .. } | ServiceState::Stopping(_) | ServiceState::Retrying { .. } => {
            StateIcon::Busy
        }
        ServiceState::Exited => StateIcon::Finished,
        ServiceState::Failed(_) => StateIcon::Failed,
        ServiceState::Degraded => StateIcon::Degraded,
        ServiceState::Stopped => StateIcon::Stopped,
    }
}
