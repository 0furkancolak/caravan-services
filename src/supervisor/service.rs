use std::sync::Arc;
use std::time::{Duration, Instant};

use super::backoff::Backoff;
use crate::config::{ReadyWhen, ServiceSpec};
use crate::process::ServiceProcess;
use crate::readiness::{HealthMonitor, ReadinessProbe};
use crate::watcher::Watcher;

/// Stays the same for the whole run, also when a reload changes the order of the services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServiceId(pub u64);

pub struct Service {
    pub(super) id: ServiceId,
    pub(super) name: Arc<str>,
    pub(super) spec: ServiceSpec,
    pub(super) state: ServiceState,
    pub(super) process: Option<ServiceProcess>,
    pub(super) started_at: Option<Instant>,
    #[cfg(feature = "gui")]
    pub(super) start_count: u32,
    /// Present while the service is starting.
    pub(super) probe: Option<ReadinessProbe>,
    /// Present while the service is ready, if its check is to be repeated.
    pub(super) health: Option<HealthMonitor>,
    pub(super) watcher: Option<Watcher>,
    pub(super) backoff: Backoff,
    /// Restarts as soon as the services that depend on it have stopped.
    pub(super) waits_for_dependents: bool,
    /// The dependencies last named in the log, to write them only when they change.
    pub(super) announced_wait: Vec<String>,
    /// No longer in the config file. It disappears as soon as its process has ended.
    pub(super) is_removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    /// Not started yet, because a dependency is not ready.
    Waiting,
    /// Started, but it does not pass its ready check yet.
    Starting {
        deadline: Instant,
    },
    Running,
    /// Runs, but no longer passes its check.
    Degraded,
    Stopping(AfterStop),
    Exited,
    /// Failed, and starts again by itself at the given time.
    Retrying {
        at: Instant,
        reason: String,
    },
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterStop {
    Restart,
    StayStopped,
    Fail(String),
}

/// How a state should look, independent of the kind of screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Busy,
    Done,
    Bad,
    Quiet,
}

impl ServiceState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Starting { .. } => "starting",
            Self::Running => "running",
            Self::Degraded => "degraded",
            Self::Stopping(_) => "stopping",
            Self::Exited => "exited",
            Self::Retrying { .. } => "retrying",
            Self::Failed(_) => "failed",
            Self::Stopped => "stopped",
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Self::Running => Tone::Good,
            Self::Starting { .. } | Self::Stopping(_) | Self::Retrying { .. } => Tone::Busy,
            Self::Exited => Tone::Done,
            Self::Failed(_) | Self::Degraded => Tone::Bad,
            Self::Waiting | Self::Stopped => Tone::Quiet,
        }
    }
}

impl Service {
    pub(super) fn new(id: ServiceId, spec: ServiceSpec) -> Self {
        Self {
            id,
            name: Arc::from(spec.name.as_str()),
            spec,
            state: ServiceState::Waiting,
            process: None,
            started_at: None,
            #[cfg(feature = "gui")]
            start_count: 0,
            probe: None,
            health: None,
            watcher: None,
            waits_for_dependents: false,
            backoff: Backoff::default(),
            announced_wait: Vec::new(),
            is_removed: false,
        }
    }

    pub fn id(&self) -> ServiceId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn state(&self) -> &ServiceState {
        &self.state
    }

    /// Whether there is something to stop: a process, or a start that is still to come.
    pub fn is_active(&self) -> bool {
        match self.state {
            ServiceState::Waiting | ServiceState::Retrying { .. } => true,
            ServiceState::Starting { .. } | ServiceState::Running | ServiceState::Degraded => true,
            ServiceState::Stopping(AfterStop::Restart) => true,
            ServiceState::Stopping(_) => false,
            ServiceState::Exited | ServiceState::Failed(_) | ServiceState::Stopped => false,
        }
    }

    pub(super) fn is_stopped_by_user(&self) -> bool {
        matches!(self.state, ServiceState::Stopped | ServiceState::Stopping(AfterStop::StayStopped))
    }

    pub(super) fn wait_to_start(&mut self) {
        self.state = ServiceState::Waiting;
        self.announced_wait.clear();
    }

    /// The main process has ended and only the clean-up remains.
    pub(super) fn is_ending(&self) -> bool {
        self.process.as_ref().is_some_and(ServiceProcess::has_exited)
    }

    /// How long the current process has been running.
    pub fn uptime(&self, now: Instant) -> Option<Duration> {
        self.started_at.map(|started_at| now.saturating_duration_since(started_at))
    }

    /// Also the id of the process group.
    pub fn process_id(&self) -> Option<u32> {
        self.process.as_ref().map(ServiceProcess::id)
    }

    pub fn url(&self) -> Option<&str> {
        self.spec.url.as_deref()
    }

    pub fn port(&self) -> Option<u16> {
        self.spec.port()
    }

    pub(super) fn ready_target(&self) -> String {
        match &self.spec.ready {
            ReadyWhen::Passes(check) => check.describe(),
            ReadyWhen::Started | ReadyWhen::Finished => "the service".to_string(),
        }
    }

    /// A service without a ready check that ended successfully also counts, so that
    /// a quick preparation step does not hold back the services after it.
    pub fn satisfies_dependents(&self) -> bool {
        if self.waits_for_dependents {
            return false;
        }
        match (&self.state, &self.spec.ready) {
            (ServiceState::Running, ReadyWhen::Finished) => false,
            (ServiceState::Running, _) => !self.is_ending(),
            (ServiceState::Exited, ReadyWhen::Started | ReadyWhen::Finished) => true,
            _ => false,
        }
    }
}
