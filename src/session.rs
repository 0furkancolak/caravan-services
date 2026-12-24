//! What every screen shows and does: the services, their logs and the config file.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::{Config, ConfigSource};
use crate::log_buffer::{LogBuffer, LogLine};
use crate::supervisor::{LogEntry, LogSource, ReloadSummary, Service, ServiceId, Supervisor};

#[cfg(test)]
mod tests;

/// Short lines, so that they fit beside a wide list on a narrow terminal.
pub const CONFIG_CHANGED: [&str; 3] =
    ["config file has changed", "old one is still in use", "reload to use the new one"];

pub struct Session {
    supervisor: Supervisor,
    config: ConfigSource,
    logs: BTreeMap<ServiceId, LogBuffer>,
    combined_log: LogBuffer,
    notice: Option<Notice>,
}

/// Which log a screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogChoice {
    All,
    Service(ServiceId),
}

/// The result of the last reload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Information,
    Error,
}

impl Session {
    pub fn new(config: Config) -> Self {
        let mut session = Self {
            supervisor: Supervisor::new(config.services),
            config: config.source,
            logs: BTreeMap::new(),
            combined_log: LogBuffer::default(),
            notice: None,
        };
        session.match_logs_to_services();
        session
    }

    pub fn tick(&mut self, now: Instant) {
        for entry in self.supervisor.tick(now) {
            self.log_entry(entry);
        }
        self.match_logs_to_services();
    }

    pub fn services(&self) -> &[Service] {
        self.supervisor.services()
    }

    pub fn service(&self, id: ServiceId) -> Option<&Service> {
        self.supervisor.service(id)
    }

    pub fn log(&self, choice: LogChoice) -> Option<&LogBuffer> {
        match choice {
            LogChoice::Service(id) => self.logs.get(&id),
            LogChoice::All => Some(&self.combined_log),
        }
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub fn start(&mut self, id: ServiceId, now: Instant) {
        self.warn_about_changed_config(id);
        self.supervisor.start(id, now);
    }

    pub fn restart(&mut self, id: ServiceId, now: Instant) {
        self.warn_about_changed_config(id);
        self.supervisor.restart(id, now);
    }

    pub fn stop(&mut self, id: ServiceId, now: Instant) {
        self.supervisor.stop(id, now);
    }

    /// Stops the service if it is active and starts it otherwise.
    pub fn toggle(&mut self, id: ServiceId, now: Instant) {
        if self.service(id).is_some_and(Service::is_active) {
            self.stop(id, now);
        } else {
            self.start(id, now);
        }
    }

    /// Reads the config file again. The services keep their old settings if it is broken.
    pub fn reload(&mut self, now: Instant) {
        if !self.supervisor.takes_orders() {
            return;
        }
        let notice = match self.config.reload() {
            Ok(config) => {
                self.config = config.source;
                let summary = self.supervisor.reload(config.services, now);
                self.match_logs_to_services();
                Notice { kind: NoticeKind::Information, text: describe(&summary) }
            }
            Err(problem) => {
                let text = format!("config not reloaded, the old one is still in use: {problem}");
                Notice { kind: NoticeKind::Error, text }
            }
        };
        self.notice = Some(notice);
    }

    /// The first request stops the services politely, the second one kills them.
    pub fn stop_or_kill(&mut self, now: Instant) {
        self.supervisor.stop_or_kill(now);
    }

    pub fn is_shutting_down(&self) -> bool {
        self.supervisor.is_shutting_down()
    }

    /// Everything has stopped after a shutdown, so the screen may close.
    pub fn is_finished(&self) -> bool {
        self.supervisor.is_shutting_down() && self.supervisor.is_idle()
    }

    pub fn shut_down_and_wait(&mut self) {
        self.supervisor.shut_down_and_wait();
    }

    pub fn failures(&self) -> Vec<String> {
        self.supervisor.failures()
    }

    fn warn_about_changed_config(&mut self, id: ServiceId) {
        let Some(service) = self.supervisor.service(id) else { return };
        if self.supervisor.is_shutting_down() || !self.config.has_changed() {
            return;
        }
        let name: Arc<str> = Arc::from(service.name());
        for text in CONFIG_CHANGED {
            let source = LogSource::Supervisor;
            self.log_entry(LogEntry { service: id, name: Arc::clone(&name), source, text: text.to_string() });
        }
    }

    #[cfg(test)]
    pub fn push_for_test(&mut self, id: ServiceId, source: LogSource, text: &str) {
        let Some(service) = self.supervisor.service(id) else { panic!("no service {id:?}") };
        let name = Arc::from(service.name());
        self.log_entry(LogEntry { service: id, name, source, text: text.to_string() });
    }

    fn log_entry(&mut self, entry: LogEntry) {
        let line = LogLine { service: entry.name, source: entry.source, text: Arc::from(entry.text) };
        self.combined_log.push(line.clone());
        self.logs.entry(entry.service).or_default().push(line);
    }

    /// Every service has a log, and the log of a removed service goes with it.
    fn match_logs_to_services(&mut self) {
        let services = self.supervisor.services();
        self.logs.retain(|id, _| services.iter().any(|service| service.id() == *id));
        for service in services {
            self.logs.entry(service.id()).or_default();
        }
    }
}

/// Orders that only the window offers.
#[cfg(feature = "gui")]
impl Session {
    pub fn start_all(&mut self, now: Instant) {
        self.supervisor.start_all(now);
    }

    pub fn stop_all(&mut self) {
        self.supervisor.stop_all();
    }

    pub fn takes_orders(&self) -> bool {
        self.supervisor.takes_orders()
    }
}

fn describe(summary: &ReloadSummary) -> String {
    let ReloadSummary { added, changed, removed } = summary;
    if *summary == ReloadSummary::default() {
        return "config reloaded, no service has changed".to_string();
    }
    format!("config reloaded: {added} added, {changed} changed, {removed} removed")
}

/// For example `45s`, `12m 03s` or `5h 07m`.
pub fn format_uptime(uptime: Duration) -> String {
    let seconds = uptime.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}
