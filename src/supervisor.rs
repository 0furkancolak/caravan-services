//! Decides which service starts, stops or restarts next. It never blocks on a service.

use std::process::ExitStatus;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::ServiceSpec;
use crate::output::OutputLine;
use crate::process::{Progress, ServiceProcess};
use crate::readiness::accepts_connections;

#[cfg(test)]
mod tests;

pub const TICK_INTERVAL: Duration = Duration::from_millis(50);
const READY_CHECK_INTERVAL: Duration = Duration::from_millis(200);
/// A tick that returns at least this many entries probably left more in the queue.
pub const OUTPUT_QUEUE_LINES: usize = 1024;

pub struct Supervisor {
    /// In start order: dependencies come before the services that need them.
    services: Vec<Service>,
    output_sender: SyncSender<OutputLine>,
    output: Receiver<OutputLine>,
    entries: Vec<LogEntry>,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    ShuttingDown,
}

pub struct Service {
    spec: ServiceSpec,
    state: ServiceState,
    process: Option<ServiceProcess>,
    /// The dependencies last named in the log, to write them only when they change.
    announced_wait: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    /// Not started yet, because a dependency is not ready.
    Waiting,
    /// Started, but its port does not accept connections yet.
    Starting {
        port: u16,
        deadline: Instant,
        next_check: Instant,
    },
    Running,
    Stopping(AfterStop),
    Exited,
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterStop {
    Restart,
    ShutDown,
    Fail(String),
}

pub struct LogEntry {
    pub service: usize,
    pub source: LogSource,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSource {
    Service,
    Supervisor,
}

impl Service {
    pub fn name(&self) -> &str {
        &self.spec.name
    }

    pub fn state(&self) -> &ServiceState {
        &self.state
    }

    fn wait_to_start(&mut self) {
        self.state = ServiceState::Waiting;
        self.announced_wait.clear();
    }

    /// The main process has ended and only the clean-up remains.
    fn is_ending(&self) -> bool {
        self.process.as_ref().is_some_and(ServiceProcess::has_exited)
    }

    /// A task without a port that ended successfully also counts, so that
    /// a quick preparation step does not hold back the services after it.
    fn satisfies_dependents(&self) -> bool {
        match self.state {
            ServiceState::Running => !self.is_ending(),
            ServiceState::Exited => self.spec.ready_port.is_none(),
            _ => false,
        }
    }
}

impl Supervisor {
    pub fn new(specs: Vec<ServiceSpec>) -> Self {
        let (output_sender, output) = sync_channel(OUTPUT_QUEUE_LINES);
        let services = specs
            .into_iter()
            .map(|spec| Service {
                spec,
                state: ServiceState::Waiting,
                process: None,
                announced_wait: Vec::new(),
            })
            .collect();
        Self { services, output_sender, output, entries: Vec::new(), phase: Phase::Running }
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
                self.check_ports(now);
                self.start_unblocked_services(now);
                self.announce_waits();
            }
            Phase::ShuttingDown => self.stop_services_without_dependents(now),
        }
        std::mem::take(&mut self.entries)
    }

    /// Restarts one service. Services that depend on it keep running.
    pub fn restart(&mut self, index: usize, now: Instant) {
        if self.phase == Phase::ShuttingDown {
            return;
        }
        let service = &mut self.services[index];
        let Some(process) = &mut service.process else {
            service.wait_to_start();
            return;
        };
        process.request_stop(now);
        // Also replaces a pending failure: the user has asked for a new attempt.
        service.state = ServiceState::Stopping(AfterStop::Restart);
        self.note(index, "restarting");
    }

    /// Later ticks stop every service, dependents before their dependencies.
    pub fn begin_shutdown(&mut self) {
        self.phase = Phase::ShuttingDown;
        for service in &mut self.services {
            match service.state {
                ServiceState::Waiting => service.state = ServiceState::Stopped,
                ServiceState::Stopping(AfterStop::Restart) => {
                    service.state = ServiceState::Stopping(AfterStop::ShutDown);
                }
                _ => {}
            }
        }
    }

    /// The first request stops the services politely, the second one kills them.
    pub fn stop_or_kill(&mut self, now: Instant) {
        match self.phase {
            Phase::Running => self.begin_shutdown(),
            Phase::ShuttingDown => self.kill_all(now),
        }
    }

    fn kill_all(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            if let Some(process) = &mut self.services[index].process {
                process.kill(now);
                self.mark_stopping(index, AfterStop::ShutDown);
            }
        }
    }

    pub fn is_shutting_down(&self) -> bool {
        self.phase == Phase::ShuttingDown
    }

    /// After a tick this means nothing runs and nothing more can start on its own.
    pub fn is_idle(&self) -> bool {
        self.services.iter().all(|service| service.process.is_none())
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
        let lines = self.output.try_iter().take(OUTPUT_QUEUE_LINES);
        self.entries.extend(lines.map(|line| LogEntry {
            service: line.service,
            source: LogSource::Service,
            text: line.text,
        }));
    }

    fn note(&mut self, service: usize, text: impl Into<String>) {
        self.entries.push(LogEntry { service, source: LogSource::Supervisor, text: text.into() });
    }

    fn advance_processes(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let Some(process) = &mut self.services[index].process else { continue };
            let state = match process.advance(now) {
                Progress::Alive => continue,
                Progress::Finished(status) => state_after_exit(&self.services[index].state, status),
                Progress::Survived => ServiceState::Failed("some processes survived SIGKILL".to_string()),
            };
            self.collect_output();
            self.services[index].process = None;
            self.enter_final_state(index, state);
        }
    }

    fn enter_final_state(&mut self, index: usize, state: ServiceState) {
        match &state {
            ServiceState::Exited => self.note(index, "exited"),
            ServiceState::Stopped => self.note(index, "stopped"),
            ServiceState::Failed(reason) => self.note(index, format!("failed: {reason}")),
            ServiceState::Waiting => return self.services[index].wait_to_start(),
            _ => {}
        }
        self.services[index].state = state;
    }

    fn check_ports(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            let ServiceState::Starting { port, deadline, next_check } = self.services[index].state else {
                continue;
            };
            if now < next_check || self.services[index].is_ending() {
                continue;
            }
            if accepts_connections(port) {
                self.services[index].state = ServiceState::Running;
                self.note(index, format!("ready on port {port}"));
            } else if now >= deadline {
                self.fail_unready_service(index, port, now);
            } else {
                let next_check = now + READY_CHECK_INTERVAL;
                self.services[index].state = ServiceState::Starting { port, deadline, next_check };
            }
        }
    }

    fn fail_unready_service(&mut self, index: usize, port: u16, now: Instant) {
        let seconds = self.services[index].spec.ready_timeout.as_secs();
        let reason = format!("port {port} was not ready within {seconds} s");
        self.stop_service(index, AfterStop::Fail(reason), now);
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
        let spec = &self.services[index].spec;
        // Another program on the port would make the readiness check pass by mistake.
        if let Some(port) = spec.ready_port.filter(|port| accepts_connections(*port)) {
            let reason = format!("port {port} is already in use");
            return self.enter_final_state(index, ServiceState::Failed(reason));
        }
        let state = state_after_start(spec, now);
        match ServiceProcess::spawn(spec, index, &self.output_sender) {
            Ok(process) => {
                self.note(index, format!("started, process {}", process.id()));
                self.services[index].process = Some(process);
                self.services[index].state = state;
            }
            Err(error) => {
                let reason = format!("could not start: {error}");
                self.enter_final_state(index, ServiceState::Failed(reason));
            }
        }
    }

    fn stop_services_without_dependents(&mut self, now: Instant) {
        for index in 0..self.services.len() {
            if self.services[index].process.is_some() && !self.has_live_dependent(index) {
                self.stop_service(index, AfterStop::ShutDown, now);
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

fn state_after_start(spec: &ServiceSpec, now: Instant) -> ServiceState {
    match spec.ready_port {
        Some(port) => ServiceState::Starting { port, deadline: now + spec.ready_timeout, next_check: now },
        None => ServiceState::Running,
    }
}

fn state_after_exit(state: &ServiceState, status: ExitStatus) -> ServiceState {
    match state {
        ServiceState::Stopping(AfterStop::Restart) => ServiceState::Waiting,
        ServiceState::Stopping(AfterStop::ShutDown) => ServiceState::Stopped,
        ServiceState::Stopping(AfterStop::Fail(reason)) => ServiceState::Failed(reason.clone()),
        ServiceState::Starting { port, .. } => {
            ServiceState::Failed(format!("ended before port {port} was ready ({status})"))
        }
        _ if status.success() => ServiceState::Exited,
        _ => ServiceState::Failed(status.to_string()),
    }
}
