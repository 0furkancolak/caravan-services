//! What every screen shows and does: the services, their logs and the config file.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::browser;
use crate::config::{Config, ConfigSource};
use crate::log_buffer::{LogBuffer, LogLine};
use crate::log_files::LogFiles;
use crate::supervisor::{LogEntry, LogSource, ReloadSummary, Service, ServiceId, Supervisor};
use crate::usage::{UsageHistory, UsageMeter};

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
    /// What has happened to the services, without their own output.
    history: LogBuffer,
    log_files: Option<LogFiles>,
    usage_meter: Option<UsageMeter>,
    usage: BTreeMap<ServiceId, UsageHistory>,
    notice: Option<Notice>,
}

/// Which log a screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogChoice {
    All,
    History,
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
            history: LogBuffer::default(),
            log_files: None,
            usage_meter: None,
            usage: BTreeMap::new(),
            notice: None,
        };
        session.match_logs_to_services();
        session
    }

    pub fn write_logs_to(&mut self, directory: PathBuf) -> io::Result<()> {
        self.log_files = Some(LogFiles::create(directory)?);
        Ok(())
    }

    /// From now on `usage` has values. A screen without them saves the effort.
    pub fn measure_usage(&mut self) {
        self.usage_meter = UsageMeter::start().ok();
    }

    /// Does everything that is due now and returns the new log lines.
    pub fn tick(&mut self, now: Instant) -> Vec<LogLine> {
        let entries = self.supervisor.tick(now);
        let lines: Vec<LogLine> = entries.into_iter().map(|entry| self.log_entry(entry, now)).collect();
        self.write_to_files(&lines);
        self.match_logs_to_services();
        self.collect_usage();
        lines
    }

    fn write_to_files(&mut self, lines: &[LogLine]) {
        let Some(files) = &mut self.log_files else { return };
        if let Err(error) = files.write(lines) {
            self.log_files = None;
            let text = format!("the output is no longer written to files: {error}");
            self.notice = Some(Notice { kind: NoticeKind::Error, text });
        }
    }

    fn collect_usage(&mut self) {
        let Some(meter) = &mut self.usage_meter else { return };
        let services = self.supervisor.services();
        let groups = services.iter().filter_map(Service::process_id).collect();
        self.usage.retain(|id, _| {
            services.iter().any(|service| service.id() == *id && service.process_id().is_some())
        });
        let Some(measured) = meter.exchange(groups) else { return };
        for service in services {
            if let Some(usage) = service.process_id().and_then(|group| measured.get(&group)) {
                self.usage.entry(service.id()).or_default().push(*usage);
            }
        }
    }

    pub fn usage(&self, id: ServiceId) -> Option<&UsageHistory> {
        self.usage.get(&id)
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
            LogChoice::History => Some(&self.history),
        }
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub fn take_notice(&mut self) -> Option<Notice> {
        self.notice.take()
    }

    pub fn open_in_browser(&mut self, id: ServiceId) {
        let Some(service) = self.supervisor.service(id) else { return };
        let problem = match service.url() {
            Some(url) => browser::open(url).err().map(|error| format!("cannot open the browser: {error}")),
            None => Some(format!("{} has no page to open, url in the config file sets one", service.name())),
        };
        if let Some(text) = problem {
            self.notice = Some(Notice { kind: NoticeKind::Error, text });
        }
    }

    pub fn start(&mut self, id: ServiceId, now: Instant) {
        self.warn_about_changed_config(id, now);
        self.supervisor.start(id, now);
    }

    pub fn restart(&mut self, id: ServiceId, now: Instant) {
        self.warn_about_changed_config(id, now);
        self.supervisor.restart(id, now);
    }

    pub fn restart_with_dependents(&mut self, id: ServiceId, now: Instant) {
        self.warn_about_changed_config(id, now);
        self.supervisor.restart_with_dependents(id, now);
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

    pub fn is_idle(&self) -> bool {
        self.supervisor.is_idle()
    }

    pub fn has_failed_service(&self) -> bool {
        self.supervisor.has_failed_service()
    }

    pub fn begin_shutdown(&mut self) {
        self.supervisor.begin_shutdown();
    }

    pub fn shut_down_and_wait(&mut self) {
        self.supervisor.shut_down_and_wait();
    }

    pub fn failures(&self) -> Vec<String> {
        self.supervisor.failures()
    }

    fn warn_about_changed_config(&mut self, id: ServiceId, now: Instant) {
        let Some(service) = self.supervisor.service(id) else { return };
        if self.supervisor.is_shutting_down() || !self.config.has_changed() {
            return;
        }
        let name: Arc<str> = Arc::from(service.name());
        for text in CONFIG_CHANGED {
            let source = LogSource::Supervisor;
            let entry = LogEntry { service: id, name: Arc::clone(&name), source, text: text.to_string() };
            self.log_entry(entry, now);
        }
    }

    #[cfg(test)]
    pub fn push_for_test(&mut self, id: ServiceId, source: LogSource, text: &str) {
        let Some(service) = self.supervisor.service(id) else { panic!("no service {id:?}") };
        let name = Arc::from(service.name());
        self.log_entry(LogEntry { service: id, name, source, text: text.to_string() }, Instant::now());
    }

    fn log_entry(&mut self, entry: LogEntry, at: Instant) -> LogLine {
        let line = LogLine { at, service: entry.name, source: entry.source, text: Arc::from(entry.text) };
        if line.source == LogSource::Supervisor {
            self.history.push(line.clone());
        }
        self.combined_log.push(line.clone());
        self.logs.entry(entry.service).or_default().push(line.clone());
        line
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

/// What only the window needs.
#[cfg(feature = "gui")]
impl Session {
    pub fn start_all(&mut self, now: Instant) {
        self.supervisor.start_all(now);
    }

    pub fn stop_all(&mut self) {
        self.supervisor.stop_all();
    }

    pub fn config_path(&self) -> &std::path::Path {
        self.config.path()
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
