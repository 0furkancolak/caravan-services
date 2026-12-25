//! What only the window offers: orders for all services at once, and more facts about each one.

use std::time::{Duration, Instant};

use crate::config::ReadyWhen;

use super::{Phase, Service, ServiceId, ServiceState, Supervisor};

impl Supervisor {
    /// Starts what has been stopped or has failed. Finished services stay finished.
    pub fn start_all(&mut self, now: Instant) {
        let can_start =
            |service: &&Service| matches!(service.state, ServiceState::Stopped | ServiceState::Failed(_));
        let ids: Vec<ServiceId> = self.services.iter().filter(can_start).map(Service::id).collect();
        for id in ids {
            self.start(id, now);
        }
    }

    /// Later ticks stop every service in the same order as a shutdown.
    pub fn stop_all(&mut self) {
        if self.phase == Phase::Running {
            self.phase = Phase::StoppingAll;
            self.cancel_starts();
        }
    }
}

impl Service {
    pub fn dependencies(&self) -> &[String] {
        &self.spec.depends_on
    }

    /// What tells that the service works, for example `port 5432`.
    pub fn check(&self) -> Option<String> {
        match &self.spec.ready {
            ReadyWhen::Passes(check) => Some(check.describe()),
            ReadyWhen::Started | ReadyWhen::Finished => None,
        }
    }

    /// How often the check is repeated while the service runs.
    pub fn health_interval(&self) -> Option<Duration> {
        self.spec.health_interval
    }

    pub fn is_task(&self) -> bool {
        self.spec.ready == ReadyWhen::Finished
    }

    /// Counts the starts after the first one, by the user or automatic.
    pub fn restart_count(&self) -> u32 {
        self.start_count.saturating_sub(1)
    }
}
