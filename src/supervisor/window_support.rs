//! What only the window offers: orders for all services at once, and more facts about each one.

use std::time::Instant;

use super::{Phase, Service, ServiceId, ServiceState, Supervisor};
use crate::process::ServiceProcess;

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
    pub fn process_id(&self) -> Option<u32> {
        self.process.as_ref().map(ServiceProcess::id)
    }

    pub fn dependencies(&self) -> &[String] {
        &self.spec.depends_on
    }

    /// Counts the starts after the first one, by the user or automatic.
    pub fn restart_count(&self) -> u32 {
        self.start_count.saturating_sub(1)
    }
}

impl ServiceState {
    /// Why the service failed, also while it waits for the next attempt.
    pub fn problem(&self) -> Option<&str> {
        match self {
            Self::Failed(reason) | Self::Retrying { reason, .. } => Some(reason),
            _ => None,
        }
    }
}
