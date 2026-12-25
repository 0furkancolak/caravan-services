//! What the window shows, worked out without any drawing.

use std::ops::RangeInclusive;
use std::time::Instant;

use super::log_filter::{LogFilter, looks_like_error};
use crate::log_buffer::{LogBuffer, LogLine};
use crate::session::{LogChoice, Notice, Session, format_uptime};
use crate::supervisor::{Service, ServiceId, ServiceState};
use crate::usage::{Usage, UsageHistory};

#[cfg(test)]
mod tests;

const BYTES_PER_MEGABYTE: f32 = 1024. * 1024.;
const MEGABYTES_PER_GIGABYTE: f32 = 1024.;

#[derive(Debug, Clone, PartialEq)]
pub struct ServiceRow {
    pub id: ServiceId,
    pub name: String,
    pub condition: Condition,
    /// Why the service is not running, or what is wrong with it.
    pub explanation: Option<String>,
    pub health: Health,
    /// What is asked to find out whether the service works, and how often.
    pub check: String,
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
}

/// The state of a service without its details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Waiting,
    Starting,
    Running,
    Degraded,
    Stopping,
    Exited,
    Retrying,
    Failed,
    Stopped,
}

/// The answer to the last check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// Nothing runs that could be checked.
    Unknown,
    NotChecked,
    NotReadyYet,
    /// Asked only once, at the start.
    ReadyAtStart,
    Healthy,
    NoAnswer,
}

/// Which log is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogScope {
    Selected,
    All,
    /// Starts, failures and restarts, without the output of the services.
    Events,
}

pub struct Model {
    /// In start order.
    pub rows: Vec<ServiceRow>,
    pub lines: Vec<LogLine>,
    pub error_count: usize,
    pub notice: Option<Notice>,
    /// The program is about to end.
    pub is_stopping: bool,
    takes_orders: bool,
    /// Orders by key go to this service, whichever log is open.
    selected: Option<ServiceId>,
    scope: LogScope,
    filter: LogFilter,
    filter_problem: Option<&'static str>,
    /// While the user reads older lines, the log on the screen stands still.
    is_following: bool,
    marked: Option<MarkedLines>,
    shown: Option<ShownLog>,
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
            takes_orders: true,
            selected: None,
            scope: LogScope::Selected,
            filter: LogFilter::default(),
            filter_problem: None,
            is_following: true,
            marked: None,
            shown: None,
        }
    }

    /// Returns whether the window has to be drawn again.
    pub fn refresh(&mut self, session: &Session, now: Instant) -> bool {
        let mut has_changed = replace(&mut self.rows, rows(session, now));
        has_changed |= replace(&mut self.notice, session.notice().cloned());
        has_changed |= replace(&mut self.is_stopping, session.is_shutting_down());
        has_changed |= replace(&mut self.takes_orders, session.takes_orders());
        let is_known = self.selected.is_some_and(|id| session.service(id).is_some());
        if !is_known {
            self.selected = self.rows.first().map(|row| row.id);
            self.look_at_new_log();
        }
        if let Some(log) = session.log(self.choice()) {
            has_changed |= self.refresh_lines(log);
        }
        has_changed
    }

    fn refresh_lines(&mut self, log: &LogBuffer) -> bool {
        let next_number = log.first_number() + log.lines().len() as u64;
        let choice = self.choice();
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
        self.rows.iter().any(|row| matches!(row.condition, Condition::Stopped | Condition::Failed))
    }

    pub fn can_stop_all(&self) -> bool {
        self.rows.iter().any(|row| row.is_active)
    }

    pub fn running_count(&self) -> usize {
        self.rows.iter().filter(|row| row.condition == Condition::Running).count()
    }

    pub fn row(&self, id: ServiceId) -> Option<&ServiceRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn total_usage(&self) -> Usage {
        let latest = self.rows.iter().filter_map(|row| row.usage.latest());
        latest.fold(Usage::default(), |sum, usage| Usage {
            cpu_percent: sum.cpu_percent + usage.cpu_percent,
            memory_bytes: sum.memory_bytes + usage.memory_bytes,
        })
    }

    /// Of all services in the last minutes, so that their charts can share one scale.
    pub fn highest_cpu(&self) -> f32 {
        let samples = self.rows.iter().flat_map(|row| row.usage.samples());
        samples.map(|usage| usage.cpu_percent).fold(0., f32::max)
    }

    pub fn choice(&self) -> LogChoice {
        match (self.scope, self.selected) {
            (LogScope::Selected, Some(id)) => LogChoice::Service(id),
            (LogScope::Selected, None) | (LogScope::All, _) => LogChoice::All,
            (LogScope::Events, _) => LogChoice::History,
        }
    }

    pub fn scope(&self) -> LogScope {
        self.scope
    }

    pub fn selected(&self) -> Option<ServiceId> {
        self.selected
    }

    /// Where the selected service stands in the list.
    pub fn selected_position(&self) -> Option<usize> {
        self.rows.iter().position(|row| Some(row.id) == self.selected)
    }

    /// Also opens the log of the service.
    pub fn select(&mut self, id: ServiceId) {
        self.selected = Some(id);
        self.show(LogScope::Selected);
    }

    pub fn show(&mut self, scope: LogScope) {
        self.scope = scope;
        self.look_at_new_log();
    }

    pub fn show_next_log(&mut self) {
        self.show(match self.scope {
            LogScope::Selected => LogScope::All,
            LogScope::All => LogScope::Events,
            LogScope::Events => LogScope::Selected,
        });
    }

    fn look_at_new_log(&mut self) {
        self.is_following = true;
        self.marked = None;
    }

    pub fn select_previous(&mut self) {
        self.select_at(self.selected_position().and_then(|position| position.checked_sub(1)));
    }

    pub fn select_next(&mut self) {
        self.select_at(self.selected_position().map(|position| position + 1));
    }

    fn select_at(&mut self, position: Option<usize>) {
        if let Some(row) = position.and_then(|position| self.rows.get(position)) {
            self.select(row.id);
        }
    }

    /// The first service that the selected one needs.
    pub fn select_dependency(&mut self) {
        let Some(row) = self.selected.and_then(|id| self.row(id)) else { return };
        self.select_at(self.rows.iter().position(|other| row.dependencies.contains(&other.name)));
    }

    /// The first service that needs the selected one.
    pub fn select_dependent(&mut self) {
        let Some(row) = self.selected.and_then(|id| self.row(id)) else { return };
        self.select_at(self.rows.iter().position(|other| other.dependencies.contains(&row.name)));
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
        matches!(self.condition, Condition::Failed | Condition::Degraded | Condition::Retrying)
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
        if row.condition == Condition::Waiting {
            row.explanation = Some(describe_wait(&row, session));
        }
        rows.push(row);
    }
    rows
}

fn row(service: &Service, usage: UsageHistory, now: Instant) -> ServiceRow {
    let condition = Condition::of(service.state());
    ServiceRow {
        id: service.id(),
        name: service.name().to_string(),
        condition,
        explanation: explanation(service, now),
        health: health(service, condition),
        check: describe_check(service),
        broken_dependency: None,
        port: service.port(),
        has_page: service.url().is_some(),
        uptime: service.uptime(now).map(format_uptime),
        process_id: service.process_id(),
        usage,
        dependencies: service.dependencies().to_vec(),
        restart_count: service.restart_count(),
        is_active: service.is_active(),
    }
}

fn describe_wait(row: &ServiceRow, session: &Session) -> String {
    if let Some(broken) = &row.broken_dependency {
        return format!("held back by {broken}, which has a problem");
    }
    let is_missing = |name: &&str| {
        let mut services = session.services().iter();
        services.any(|service| service.name() == *name && !service.satisfies_dependents())
    };
    let missing: Vec<&str> = row.dependencies.iter().map(String::as_str).filter(is_missing).collect();
    if missing.is_empty() {
        "about to start".to_string()
    } else {
        format!("waits for {}", missing.join(", "))
    }
}

fn explanation(service: &Service, now: Instant) -> Option<String> {
    match service.state() {
        ServiceState::Failed(reason) => Some(reason.clone()),
        ServiceState::Retrying { at, reason } => {
            let seconds = at.saturating_duration_since(now).as_secs() + 1;
            Some(format!("{reason}, starts again in {seconds} s"))
        }
        ServiceState::Degraded => Some(format!("{} no longer answers", service.check()?)),
        _ => None,
    }
}

fn health(service: &Service, condition: Condition) -> Health {
    let is_checked = service.check().is_some();
    match condition {
        Condition::Running | Condition::Stopping | Condition::Starting if !is_checked => Health::NotChecked,
        Condition::Starting => Health::NotReadyYet,
        Condition::Running if service.health_interval().is_some() => Health::Healthy,
        Condition::Running => Health::ReadyAtStart,
        Condition::Degraded => Health::NoAnswer,
        _ => Health::Unknown,
    }
}

fn describe_check(service: &Service) -> String {
    match (service.check(), service.health_interval()) {
        (Some(check), Some(interval)) => format!("{check}, every {} s", interval.as_secs()),
        (Some(check), None) => format!("{check}, at the start"),
        (None, _) if service.is_task() => "None, runs once".to_string(),
        (None, _) => "None".to_string(),
    }
}

impl Condition {
    fn of(state: &ServiceState) -> Self {
        match state {
            ServiceState::Waiting => Self::Waiting,
            ServiceState::Starting { .. } => Self::Starting,
            ServiceState::Running => Self::Running,
            ServiceState::Degraded => Self::Degraded,
            ServiceState::Stopping(_) => Self::Stopping,
            ServiceState::Exited => Self::Exited,
            ServiceState::Retrying { .. } => Self::Retrying,
            ServiceState::Failed(_) => Self::Failed,
            ServiceState::Stopped => Self::Stopped,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Starting => "Starting",
            Self::Running => "Running",
            Self::Degraded => "Degraded",
            Self::Stopping => "Stopping",
            Self::Exited => "Finished",
            Self::Retrying => "Retrying",
            Self::Failed => "Failed",
            Self::Stopped => "Stopped",
        }
    }
}

impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::NotChecked => "Not checked",
            Self::NotReadyYet => "Not ready yet",
            Self::ReadyAtStart => "Ready at start",
            Self::Healthy => "Healthy",
            Self::NoAnswer => "No answer",
        }
    }
}

pub fn cpu_text(percent: f32) -> String {
    format!("{percent:.0}%")
}

pub fn memory_text(bytes: u64) -> String {
    let megabytes = bytes as f32 / BYTES_PER_MEGABYTE;
    if megabytes < MEGABYTES_PER_GIGABYTE {
        format!("{megabytes:.0} MB")
    } else {
        format!("{:.1} GB", megabytes / MEGABYTES_PER_GIGABYTE)
    }
}
