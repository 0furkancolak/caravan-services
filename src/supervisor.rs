//! Decides which service starts, stops or restarts next. It never blocks on a service.

use std::io;
use std::process::ExitStatus;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::{ReadyWhen, RestartPolicy, ServiceSpec};
use crate::launch;
use crate::output::OutputLine;
use crate::port_owner;
use crate::process::{Progress, ServiceProcess};
use crate::readiness::{HealthMonitor, ReadinessProbe, accepts_connections};
use crate::watcher::{MAX_FILES, Watcher};
use backoff::{Backoff, MAX_ATTEMPTS};

pub use reload::ReloadSummary;
pub use service::{AfterStop, Service, ServiceId, ServiceState, Tone};

mod backoff;
mod reload;
mod service;
#[cfg(test)]
mod tests;
#[cfg(feature = "gui")]
mod window_support;

pub const TICK_INTERVAL: Duration = Duration::from_millis(50);
/// A tick that returns at least this many entries probably left more in the queue.
pub const OUTPUT_QUEUE_LINES: usize = 1024;

/// What a shell answers when it does not find a program.
const SHELL_COMMAND_NOT_FOUND: i32 = if cfg!(all(windows, not(test))) { 9009 } else { 127 };
const SURVIVED: &str =
    if cfg!(windows) { "some processes could not be ended" } else { "some processes survived SIGKILL" };
const NOT_FOUND: &str = "a program in the command was not found";
const NOT_FOUND_IN_BUNDLE: &str = "a program in the command was not found: an app opened from Finder does not \
     know the PATH of your terminal, so set PATH in environment or start caravan-services from a terminal";

pub struct Supervisor {
    /// In start order: dependencies come before the services that need them.
    services: Vec<Service>,
    output_sender: SyncSender<OutputLine>,
    output: Receiver<OutputLine>,
    entries: Vec<LogEntry>,
    phase: Phase,
    next_id: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    /// Stops everything, dependents first, and then waits for the user again.
    #[cfg(feature = "gui")]
    StoppingAll,
    ShuttingDown,
}

pub struct LogEntry {
    pub service: ServiceId,
    pub name: Arc<str>,
    pub source: LogSource,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSource {
    Service,
    Supervisor,
}

impl Supervisor {
    pub fn new(specs: Vec<ServiceSpec>) -> Self {
        let (output_sender, output) = sync_channel(OUTPUT_QUEUE_LINES);
        let mut supervisor = Self {
            services: Vec::new(),
            output_sender,
            output,
            entries: Vec::new(),
            phase: Phase::Running,
            next_id: 0,
        };
        for spec in specs {
            supervisor.add_service(spec);
        }
        supervisor
    }

    fn add_service(&mut self, spec: ServiceSpec) {
        self.services.push(Service::new(ServiceId(self.next_id), spec));
        self.next_id += 1;
    }

    pub fn services(&self) -> &[Service] {
        &self.services
    }

    /// Does everything that is due now and returns the new log entries.
    pub fn tick(&mut self, now: Instant) -> Vec<LogEntry> {
        self.collect_output();
        self.advance_processes(now);
        match self.phase {
            Phase::Running => {
                self.check_readiness(now);
                self.check_health(now);
                self.check_watched_files(now);
                self.continue_group_restarts(now);
                self.wake_retries(now);
                self.start_unblocked_services(now);
                self.announce_waits();
            }
            #[cfg(feature = "gui")]
            Phase::StoppingAll if self.is_idle() => self.phase = Phase::Running,
            _ => self.stop_services_without_dependents(now),
        }
        std::mem::take(&mut self.entries)
    }

    /// Starts a service that does not run. Nothing happens if it runs already.
    pub fn start(&mut self, id: ServiceId, now: Instant) {
        if self.service(id).is_some_and(|service| !service.is_active()) {
            self.restart(id, now);
        }
    }

    /// Restarts one service. Services that depend on it keep running.
    pub fn restart(&mut self, id: ServiceId, now: Instant) {
        let Some(index) = self.controllable(id) else { return };
        let service = &mut self.services[index];
        service.backoff = Backoff::default();
        service.waits_for_dependents = false;
        let Some(process) = &mut service.process else {
            service.wait_to_start();
            return;
        };
        process.request_stop(now);
        // Also replaces a pending failure: the user has asked for a new attempt.
        service.state = ServiceState::Stopping(AfterStop::Restart);
        self.note(index, "restarting");
    }

    /// Stops one service until the user starts it again. Services that depend on it keep running.
    pub fn stop(&mut self, id: ServiceId, now: Instant) {
        let Some(index) = self.controllable(id) else { return };
        let service = &mut self.services[index];
        service.waits_for_dependents = false;
        if let Some(process) = &mut service.process {
            process.request_stop(now);
            service.state = ServiceState::Stopping(AfterStop::StayStopped);
        } else if service.is_active() {
            self.enter_state(index, ServiceState::Stopped);
        }
    }

    pub fn service(&self, id: ServiceId) -> Option<&Service> {
        self.services.iter().find(|service| service.id == id)
    }

    /// The user cannot control a service while everything stops, or one that a reload has removed.
    fn controllable(&self, id: ServiceId) -> Option<usize> {
        if self.phase != Phase::Running {
            return None;
        }
        self.services.iter().position(|service| service.id == id && !service.is_removed)
    }

    /// Later ticks stop every service, dependents before their dependencies.
    pub fn begin_shutdown(&mut self) {
        self.phase = Phase::ShuttingDown;
        self.cancel_starts();
    }

    fn cancel_starts(&mut self) {
        for service in &mut self.services {
            service.waits_for_dependents = false;
            match &service.state {
                ServiceState::Waiting => service.state = ServiceState::Stopped,
                ServiceState::Retrying { reason, .. } => {
                    service.state = ServiceState::Failed(reason.clone());
                }
                ServiceState::Stopping(AfterStop::Restart) => {
                    service.state = ServiceState::Stopping(AfterStop::StayStopped);
                }
                _ => {}
            }
        }
    }

    /// The first request stops the services politely, the second one kills them.
    pub fn stop_or_kill(&mut self, now: Instant) {
        match self.phase {
            Phase::ShuttingDown => self.kill_all(now),
            _ => self.begin_shutdown(),
        }
    }

    fn kill_all(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            if let Some(process) = &mut self.services[index].process {
                process.kill(now);
                self.mark_stopping(index, AfterStop::StayStopped);
            }
        }
    }

    /// While everything stops, the services take no other orders.
    pub fn takes_orders(&self) -> bool {
        self.phase == Phase::Running
    }

    pub fn is_shutting_down(&self) -> bool {
        self.phase == Phase::ShuttingDown
    }

    /// After a tick this means nothing runs and nothing more can start on its own.
    pub fn is_idle(&self) -> bool {
        let is_idle = |service: &Service| {
            service.process.is_none() && !matches!(service.state, ServiceState::Retrying { .. })
        };
        self.services.iter().all(is_idle)
    }

    /// Stops what still runs and waits for it. The remaining output is dropped.
    pub fn shut_down_and_wait(&mut self) {
        if self.is_idle() {
            return;
        }
        self.begin_shutdown();
        while !self.is_idle() {
            self.tick(Instant::now());
            thread::sleep(TICK_INTERVAL);
        }
    }

    /// Describes the services that failed or could never start.
    pub fn failures(&self) -> Vec<String> {
        let describe = |(index, service): (usize, &Service)| match &service.state {
            ServiceState::Failed(reason) => Some(format!("{}: {reason}", service.name())),
            ServiceState::Waiting => {
                let missing = self.missing_dependencies(index).join(", ");
                Some(format!("{}: could not start without {missing}", service.name()))
            }
            _ => None,
        };
        self.services.iter().enumerate().filter_map(describe).collect()
    }

    pub fn has_failed_service(&self) -> bool {
        self.services.iter().any(|service| matches!(service.state, ServiceState::Failed(_)))
    }

    /// Limited to one full queue, so a very chatty service cannot keep the loop here.
    fn collect_output(&mut self) {
        for line in self.output.try_iter().take(OUTPUT_QUEUE_LINES) {
            let Some(service) = self.services.iter().find(|service| service.id == line.service) else {
                continue;
            };
            let name = Arc::clone(&service.name);
            let source = LogSource::Service;
            self.entries.push(LogEntry { service: line.service, name, source, text: line.text });
        }
    }

    fn note(&mut self, index: usize, text: impl Into<String>) {
        let Service { id, name, .. } = &self.services[index];
        let source = LogSource::Supervisor;
        self.entries.push(LogEntry { service: *id, name: Arc::clone(name), source, text: text.into() });
    }

    fn advance_processes(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let Some(process) = &mut self.services[index].process else { continue };
            let progress = process.advance(now);
            if matches!(progress, Progress::Alive) {
                continue;
            }
            self.collect_output();
            self.services[index].process = None;
            self.services[index].probe = None;
            self.services[index].health = None;
            match progress {
                Progress::Finished(status) => self.finish_service(index, status, now),
                _ => {
                    let reason = SURVIVED.to_string();
                    self.enter_state(index, ServiceState::Failed(reason));
                }
            }
            self.services[index].started_at = None;
        }
        self.services.retain(|service| !service.is_removed || service.process.is_some());
    }

    fn finish_service(&mut self, index: usize, status: ExitStatus, now: Instant) {
        let service = &self.services[index];
        match &service.state {
            ServiceState::Stopping(AfterStop::Restart) => self.enter_state(index, ServiceState::Waiting),
            ServiceState::Stopping(AfterStop::StayStopped) => self.enter_state(index, ServiceState::Stopped),
            ServiceState::Stopping(AfterStop::Fail(reason)) => self.fail(index, reason.clone(), now),
            ServiceState::Starting { .. } => {
                let reason = format!(
                    "ended before {} was ready ({})",
                    service.ready_target(),
                    describe_failure(status)
                );
                self.fail(index, reason, now);
            }
            _ if status.success() => self.enter_state(index, ServiceState::Exited),
            _ => self.fail(index, describe_failure(status), now),
        }
    }

    /// Decides whether a failed service gets another automatic attempt.
    fn fail(&mut self, index: usize, reason: String, now: Instant) {
        let phase = self.phase;
        let service = &mut self.services[index];
        if phase != Phase::Running || service.spec.restart == RestartPolicy::Never {
            return self.enter_state(index, ServiceState::Failed(reason));
        }
        let uptime = service.uptime(now);
        let Some(delay) = service.backoff.next_delay(uptime) else {
            let reason = format!("{reason}, gave up after {MAX_ATTEMPTS} restarts");
            return self.enter_state(index, ServiceState::Failed(reason));
        };
        let attempt = service.backoff.attempts();
        service.state = ServiceState::Retrying { at: now + delay, reason: reason.clone() };
        let seconds = delay.as_secs();
        self.note(index, format!("failed: {reason}"));
        self.note(index, format!("restart {attempt} of {MAX_ATTEMPTS} in {seconds} s"));
    }

    fn enter_state(&mut self, index: usize, state: ServiceState) {
        match &state {
            ServiceState::Exited => self.note(index, "exited"),
            ServiceState::Stopped => self.note(index, "stopped"),
            ServiceState::Failed(reason) => self.note(index, format!("failed: {reason}")),
            ServiceState::Waiting => return self.services[index].wait_to_start(),
            _ => {}
        }
        self.services[index].state = state;
    }

    fn wake_retries(&mut self, now: Instant) {
        for service in &mut self.services {
            if matches!(service.state, ServiceState::Retrying { at, .. } if now >= at) {
                service.wait_to_start();
            }
        }
    }

    fn check_readiness(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let service = &self.services[index];
            let ServiceState::Starting { deadline } = service.state else { continue };
            if service.is_ending() {
                continue;
            }
            if service.probe.as_ref().is_some_and(ReadinessProbe::is_ready) {
                self.enter_ready_state(index);
            } else if now >= deadline {
                let seconds = service.spec.ready_timeout.as_secs();
                let reason = format!("{} was not ready within {seconds} s", service.ready_target());
                self.stop_service(index, AfterStop::Fail(reason), now);
            }
        }
    }

    fn enter_ready_state(&mut self, index: usize) {
        let service = &mut self.services[index];
        service.state = ServiceState::Running;
        service.probe = None;
        let target = service.ready_target();
        if let (ReadyWhen::Passes(check), Some(interval)) =
            (&service.spec.ready, service.spec.health_interval)
        {
            // Without a thread for it the service still runs, only unchecked.
            service.health = HealthMonitor::start(check.clone(), interval).ok();
        }
        self.note(index, format!("ready on {target}"));
    }

    /// A degraded service is restarted if it may restart by itself, and only marked otherwise.
    fn check_health(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let service = &self.services[index];
            let Some(health) = service.health.as_ref().filter(|_| !service.is_ending()) else { continue };
            let problem = format!("{} no longer answers", service.ready_target());
            match (&service.state, health.is_failing()) {
                (ServiceState::Running, true) if service.spec.restart == RestartPolicy::OnFailure => {
                    self.note(index, format!("degraded: {problem}"));
                    self.stop_service(index, AfterStop::Fail(problem), now);
                }
                (ServiceState::Running, true) => {
                    self.services[index].state = ServiceState::Degraded;
                    self.note(index, format!("degraded: {problem}"));
                }
                (ServiceState::Degraded, false) => {
                    self.services[index].state = ServiceState::Running;
                    self.note(index, "healthy again");
                }
                _ => {}
            }
        }
    }

    fn check_watched_files(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let service = &self.services[index];
            let Some(watcher) = &service.watcher else { continue };
            if watcher.take_overload() {
                self.note(
                    index,
                    format!("watch covers more than {MAX_FILES} files, changes are not noticed"),
                );
                continue;
            }
            let may_restart = !matches!(
                service.state,
                ServiceState::Stopped | ServiceState::Stopping(_) | ServiceState::Waiting
            );
            let id = service.id;
            if watcher.take_change() && may_restart {
                self.note(index, "watched files have changed");
                self.restart(id, now);
            }
        }
    }

    /// Restarts a service together with everything that needs it, except what the user has
    /// stopped. They stop in the order of a shutdown, and start again when their dependencies
    /// are ready. A finished task runs again, because its result may have gone with the old service.
    pub fn restart_with_dependents(&mut self, id: ServiceId, now: Instant) {
        let Some(index) = self.controllable(id) else { return };
        let mut names = vec![self.services[index].spec.name.clone()];
        // In start order, every dependent comes after the services it needs.
        for service in &self.services[index + 1..] {
            if !service.is_stopped_by_user()
                && service.spec.depends_on.iter().any(|name| names.contains(name))
            {
                names.push(service.spec.name.clone());
            }
        }
        for service in &mut self.services {
            service.waits_for_dependents |= names.contains(&service.spec.name);
        }
        self.continue_group_restarts(now);
    }

    fn continue_group_restarts(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let service = &self.services[index];
            let name = &service.spec.name;
            let blocks = |other: &Service| {
                // Also without a process of its own, it passes on the wait for its dependents.
                let is_stopping = matches!(other.state, ServiceState::Stopping(_)) && other.process.is_some();
                (other.waits_for_dependents || is_stopping) && other.spec.depends_on.contains(name)
            };
            if service.waits_for_dependents && !self.services.iter().any(blocks) {
                let id = service.id;
                self.restart(id, now);
            }
        }
    }

    fn start_unblocked_services(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            if self.services[index].state == ServiceState::Waiting
                && self.missing_dependencies(index).is_empty()
            {
                self.start_service(index, now);
            }
        }
    }

    fn missing_dependencies(&self, index: usize) -> Vec<&str> {
        let is_ready = |name: &str| {
            self.services.iter().any(|service| service.name() == name && service.satisfies_dependents())
        };
        let dependencies = self.services[index].spec.depends_on.iter().map(String::as_str);
        dependencies.filter(|name| !is_ready(name)).collect()
    }

    fn announce_waits(&mut self) {
        for index in 0..self.services.len() {
            if self.services[index].state != ServiceState::Waiting {
                continue;
            }
            let missing: Vec<String> =
                self.missing_dependencies(index).into_iter().map(str::to_string).collect();
            if missing != self.services[index].announced_wait {
                self.note(index, format!("waiting for {}", missing.join(", ")));
                self.services[index].announced_wait = missing;
            }
        }
    }

    fn start_service(&mut self, index: usize, now: Instant) {
        // Another program on the port would make the readiness check pass by mistake.
        if let Some(port) = self.services[index].spec.port().filter(|port| accepts_connections(*port)) {
            if self.is_any_service_stopping() {
                // After a reload the port may belong to a service that is about to release it.
                return;
            }
            let owner = port_owner::find(port).map(|owner| format!(" by {owner}")).unwrap_or_default();
            return self.fail(index, format!("port {port} is already in use{owner}"), now);
        }
        match self.spawn_service(index, now) {
            Ok(process_id) => self.note(index, format!("started, process {process_id}")),
            Err(error) => self.fail(index, format!("could not start: {error}"), now),
        }
    }

    fn spawn_service(&mut self, index: usize, now: Instant) -> io::Result<u32> {
        let service = &mut self.services[index];
        let process = ServiceProcess::spawn(&service.spec, service.id, &self.output_sender)?;
        let process_id = process.id();
        service.state = match &service.spec.ready {
            ReadyWhen::Passes(check) => {
                service.probe = Some(ReadinessProbe::start(check.clone())?);
                ServiceState::Starting { deadline: now + service.spec.ready_timeout }
            }
            ReadyWhen::Started | ReadyWhen::Finished => ServiceState::Running,
        };
        if service.watcher.is_none() && !service.spec.watch.is_empty() {
            service.watcher = Some(Watcher::start(service.spec.watch.clone())?);
        }
        service.process = Some(process);
        service.started_at = Some(now);
        #[cfg(feature = "gui")]
        {
            service.start_count += 1;
        }
        Ok(process_id)
    }

    fn is_any_service_stopping(&self) -> bool {
        self.services.iter().any(|service| matches!(service.state, ServiceState::Stopping(_)))
    }

    fn stop_services_without_dependents(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            if self.services[index].process.is_some() && !self.has_live_dependent(index) {
                self.stop_service(index, AfterStop::StayStopped, now);
            }
        }
    }

    fn has_live_dependent(&self, index: usize) -> bool {
        let name = &self.services[index].spec.name;
        self.services
            .iter()
            .any(|service| service.process.is_some() && service.spec.depends_on.contains(name))
    }

    fn stop_service(&mut self, index: usize, after: AfterStop, now: Instant) {
        if let Some(process) = &mut self.services[index].process {
            process.request_stop(now);
            self.mark_stopping(index, after);
        }
    }

    /// The first reason to stop wins, so a failure is not reported as a normal stop.
    fn mark_stopping(&mut self, index: usize, after: AfterStop) {
        let state = &mut self.services[index].state;
        if !matches!(state, ServiceState::Stopping(_)) {
            *state = ServiceState::Stopping(after);
        }
    }
}

/// Without the reason behind it, the number says nothing to somebody who has started the
/// application with a double click, where `PATH` is shorter than in a terminal.
fn describe_failure(status: ExitStatus) -> String {
    if status.code() != Some(SHELL_COMMAND_NOT_FOUND) {
        return status.to_string();
    }
    let hint = if launch::is_in_app_bundle() { NOT_FOUND_IN_BUNDLE } else { NOT_FOUND };
    format!("{status}, {hint}")
}
