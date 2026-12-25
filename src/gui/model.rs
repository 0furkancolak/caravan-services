//! What the window shows, worked out without any drawing.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use super::log_filter::{LogFilter, looks_like_error};
use super::map::{Stop, reading_order};
use super::tabs::Tabs;
use crate::log_buffer::{LogBuffer, LogLine};
use crate::session::{LogChoice, Notice, Session, format_uptime};
use crate::supervisor::{Service, ServiceId, ServiceState, Tone};
use crate::usage::UsageHistory;

#[cfg(test)]
mod tests;

/// How long an arrow takes to fill once the service at its start is ready.
const FILL_TIME: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, PartialEq)]
pub struct ServiceRow {
    pub id: ServiceId,
    pub name: String,
    pub state: &'static str,
    pub tone: Tone,
    pub icon: StateIcon,
    /// Why the service has failed.
    pub problem: Option<String>,
    /// The broken service that this one needs, directly or through others.
    pub broken_dependency: Option<String>,
    pub port: Option<u16>,
    pub has_page: bool,
    pub uptime: Option<String>,
    pub process_id: Option<u32>,
    pub usage: UsageHistory,
    pub dependencies: Vec<String>,
    pub restart_count: u32,
    /// Decides between a stop and a start button.
    pub is_active: bool,
    /// The services that depend on this one may start.
    pub is_ready: bool,
    pub kind: ServiceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    LongRunning,
    /// Ends by itself, as a migration does.
    Task,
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

/// What an arrow of the map shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flow {
    /// The service at the start is not ready.
    Empty,
    /// Filled up to this share.
    Filled(f32),
    /// Leads from a broken service to one that needs it.
    Broken,
}

pub struct Model {
    /// In start order.
    pub rows: Vec<ServiceRow>,
    pub lines: Vec<LogLine>,
    pub error_count: usize,
    pub notice: Option<Notice>,
    /// The program is about to end.
    pub is_stopping: bool,
    pub tabs: Tabs,
    takes_orders: bool,
    /// Orders by key go to this service, whichever log is open.
    selected: Option<ServiceId>,
    filter: LogFilter,
    filter_problem: Option<&'static str>,
    /// While the user reads older lines, the log on the screen stands still.
    is_following: bool,
    marked: Option<MarkedLines>,
    shown: Option<ShownLog>,
    ready_since: BTreeMap<ServiceId, Instant>,
}

/// Lines that the user has marked, as positions in the shown log.
#[derive(Debug, Clone, Copy)]
struct MarkedLines {
    first_click: usize,
    last_click: usize,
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
            error_count: 0,
            notice: None,
            is_stopping: false,
            tabs: Tabs::new(),
            takes_orders: true,
            selected: None,
            filter: LogFilter::default(),
            filter_problem: None,
            is_following: true,
            marked: None,
            shown: None,
            ready_since: BTreeMap::new(),
        }
    }

    /// Returns whether the window has to be drawn again.
    pub fn refresh(&mut self, session: &Session, now: Instant) -> bool {
        let mut has_changed = replace(&mut self.rows, rows(session, now));
        has_changed |= replace(&mut self.notice, session.notice().cloned());
        has_changed |= replace(&mut self.is_stopping, session.is_shutting_down());
        has_changed |= replace(&mut self.takes_orders, session.takes_orders());
        self.remember_ready_services(now);
        self.selected = self.selected.filter(|id| session.service(*id).is_some());
        let active = self.tabs.active();
        self.tabs.close_missing(|id| session.service(id).is_some());
        if self.tabs.active() != active {
            self.look_at_new_log();
        }
        if let Some(log) = session.log(self.tabs.active()) {
            has_changed |= self.refresh_lines(log);
        }
        has_changed || self.is_filling(now)
    }

    fn remember_ready_services(&mut self, now: Instant) {
        let ready: Vec<ServiceId> = self.rows.iter().filter(|row| row.is_ready).map(|row| row.id).collect();
        self.ready_since.retain(|id, _| ready.contains(id));
        for id in ready {
            self.ready_since.entry(id).or_insert(now);
        }
    }

    /// Whether some arrow is still on its way.
    pub fn is_filling(&self, now: Instant) -> bool {
        self.ready_since.values().any(|since| now.saturating_duration_since(*since) < FILL_TIME)
    }

    pub fn flow(&self, from: ServiceId, now: Instant) -> Flow {
        let is_broken = self.row(from).is_some_and(|row| row.is_broken() || row.broken_dependency.is_some());
        match self.ready_since.get(&from) {
            _ if is_broken => Flow::Broken,
            Some(since) => {
                let elapsed = now.saturating_duration_since(*since).as_secs_f32();
                Flow::Filled((elapsed / FILL_TIME.as_secs_f32()).min(1.))
            }
            None => Flow::Empty,
        }
    }

    fn refresh_lines(&mut self, log: &LogBuffer) -> bool {
        let next_number = log.first_number() + log.lines().len() as u64;
        let choice = self.tabs.active();
        let latest = ShownLog { choice, query: self.filter.query().to_string(), next_number };
        let is_same_view = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.choice == latest.choice && shown.query == latest.query);
        if is_same_view && (!self.is_following || self.shown.as_ref() == Some(&latest)) {
            return false;
        }
        self.lines = log.lines().iter().filter(|line| self.filter.matches(&line.text)).cloned().collect();
        self.error_count = self.lines.iter().filter(|line| looks_like_error(&line.text)).count();
        self.marked = None;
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

    pub fn row(&self, id: ServiceId) -> Option<&ServiceRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn has_dependents(&self, id: ServiceId) -> bool {
        let Some(row) = self.row(id) else { return false };
        self.rows.iter().any(|other| other.dependencies.contains(&row.name))
    }

    /// The services as the map needs them.
    pub fn stops(&self) -> Vec<Stop> {
        let id_of = |name: &String| self.rows.iter().find(|row| row.name == *name).map(|row| row.id);
        let stop = |row: &ServiceRow| Stop {
            id: row.id,
            dependencies: row.dependencies.iter().filter_map(id_of).collect(),
        };
        self.rows.iter().map(stop).collect()
    }

    pub fn choice(&self) -> LogChoice {
        self.tabs.active()
    }

    pub fn selected(&self) -> Option<ServiceId> {
        self.selected
    }

    /// Opens a log in a tab that stays.
    pub fn select(&mut self, choice: LogChoice) {
        match choice {
            LogChoice::Service(id) => {
                self.selected = Some(id);
                self.tabs.keep(id);
            }
            LogChoice::All | LogChoice::History => self.tabs.show(choice),
        }
        self.look_at_new_log();
    }

    pub fn close_tab(&mut self, id: ServiceId) {
        self.tabs.close(id);
        self.look_at_new_log();
    }

    pub fn show_next_tab(&mut self) {
        self.tabs.show_next();
        if let LogChoice::Service(id) = self.tabs.active() {
            self.selected = Some(id);
        }
        self.look_at_new_log();
    }

    fn look_at_new_log(&mut self) {
        self.is_following = true;
        self.marked = None;
    }

    /// Goes through the layers of the map, and through the services of each one.
    pub fn select_previous(&mut self) {
        self.walk(|position| position.checked_sub(1));
    }

    pub fn select_next(&mut self) {
        self.walk(|position| Some(position + 1));
    }

    fn walk(&mut self, step: impl Fn(usize) -> Option<usize>) {
        let order = reading_order(&self.stops());
        let position = order.iter().position(|id| Some(*id) == self.selected);
        let next = position.map_or(Some(0), step).and_then(|position| order.get(position));
        self.pass(next.copied());
    }

    /// Goes against the first arrow that leads to the selected service.
    pub fn select_dependency(&mut self) {
        let stops = self.stops();
        let selected = stops.iter().find(|stop| Some(stop.id) == self.selected);
        self.pass(selected.and_then(|stop| stop.dependencies.first().copied()));
    }

    pub fn select_dependent(&mut self) {
        let Some(selected) = self.selected else { return self.select_next() };
        let stops = self.stops();
        self.pass(stops.iter().find(|stop| stop.dependencies.contains(&selected)).map(|stop| stop.id));
    }

    fn pass(&mut self, id: Option<ServiceId>) {
        if let Some(id) = id {
            self.selected = Some(id);
            self.tabs.preview(id);
            self.look_at_new_log();
        }
    }

    /// A pattern that is not valid leaves the lines as they are.
    pub fn search(&mut self, query: &str) {
        match LogFilter::parse(query) {
            Ok(filter) => {
                self.filter_problem = None;
                if self.filter.query() != query {
                    self.filter = filter;
                    self.look_at_new_log();
                }
            }
            Err(problem) => self.filter_problem = Some(problem),
        }
    }

    pub fn is_searching(&self) -> bool {
        self.filter.is_active()
    }

    pub fn filter_problem(&self) -> Option<&'static str> {
        self.filter_problem
    }

    pub fn is_following(&self) -> bool {
        self.is_following
    }

    pub fn set_following(&mut self, is_following: bool) {
        self.is_following = is_following;
    }

    pub fn mark_line(&mut self, position: usize) {
        self.is_following = false;
        self.marked = Some(MarkedLines { first_click: position, last_click: position });
    }

    pub fn extend_mark(&mut self, position: usize) {
        match &mut self.marked {
            Some(marked) => marked.last_click = position,
            None => self.mark_line(position),
        }
    }

    pub fn clear_mark(&mut self) {
        self.marked = None;
    }

    pub fn marked_lines(&self) -> Option<RangeInclusive<usize>> {
        let MarkedLines { first_click, last_click } = self.marked?;
        Some(first_click.min(last_click)..=first_click.max(last_click))
    }

    /// Marks the closest error above the marked line, and starts again at the end after the first.
    pub fn jump_to_error(&mut self) -> Option<usize> {
        let marked = self.marked_lines().map_or(self.lines.len(), |lines| *lines.start());
        let is_error = |position: &usize| looks_like_error(&self.lines[*position].text);
        let above = (0..marked.min(self.lines.len())).rev().find(is_error);
        let position = above.or_else(|| (0..self.lines.len()).rev().find(is_error))?;
        self.mark_line(position);
        Some(position)
    }

    /// The marked lines, or all that are shown.
    pub fn text_to_copy(&self) -> Option<String> {
        let marked = self.marked_lines().and_then(|marked| self.lines.get(marked));
        let lines = marked.unwrap_or(&self.lines);
        let text = lines.iter().map(|line| match self.choice() {
            LogChoice::Service(_) => line.text.to_string(),
            LogChoice::All | LogChoice::History => format!("{} | {}", line.service, line.text),
        });
        let text: Vec<String> = text.collect();
        (!text.is_empty()).then(|| text.join("\n"))
    }

    /// The width of the log is measured with this line.
    pub fn longest_line(&self) -> Option<usize> {
        let widths = self.lines.iter().enumerate();
        widths.max_by_key(|(_, line)| line.service.len() + line.text.len()).map(|(index, _)| index)
    }
}

impl ServiceRow {
    /// Also while it waits for the next attempt.
    pub fn is_broken(&self) -> bool {
        self.tone == Tone::Bad || self.problem.is_some()
    }
}

fn replace<T: PartialEq>(current: &mut T, new: T) -> bool {
    let has_changed = *current != new;
    *current = new;
    has_changed
}

fn rows(session: &Session, now: Instant) -> Vec<ServiceRow> {
    let mut rows: Vec<ServiceRow> = Vec::new();
    for service in session.services() {
        let usage = session.usage(service.id()).cloned().unwrap_or_default();
        let mut row = row(service, usage, now);
        if row.is_active {
            // Dependencies come first in the start order, so their rows are complete.
            let needed = rows.iter().filter(|other| row.dependencies.contains(&other.name));
            row.broken_dependency = needed.into_iter().find_map(|other| {
                if other.is_broken() { Some(other.name.clone()) } else { other.broken_dependency.clone() }
            });
        }
        rows.push(row);
    }
    rows
}

fn row(service: &Service, usage: UsageHistory, now: Instant) -> ServiceRow {
    let state = service.state();
    ServiceRow {
        id: service.id(),
        name: service.name().to_string(),
        state: state.label(),
        tone: state.tone(),
        icon: state_icon(state),
        problem: state.problem().map(str::to_string),
        broken_dependency: None,
        port: service.port(),
        has_page: service.url().is_some(),
        uptime: service.uptime(now).map(format_uptime),
        process_id: service.process_id(),
        usage,
        dependencies: service.dependencies().to_vec(),
        restart_count: service.restart_count(),
        is_active: service.is_active(),
        is_ready: service.satisfies_dependents(),
        kind: if service.is_task() { ServiceKind::Task } else { ServiceKind::LongRunning },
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
