//! Applies a new list of services to the running ones.

use std::time::Instant;

use super::service::{AfterStop, Service, ServiceState};
use super::{Phase, Supervisor};
use crate::config::ServiceSpec;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReloadSummary {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
}

impl Supervisor {
    /// Unchanged services keep running, changed ones restart, removed ones stop.
    /// A service that the user has stopped takes the new settings but stays stopped.
    pub fn reload(&mut self, specs: Vec<ServiceSpec>, now: Instant) -> ReloadSummary {
        let mut summary = ReloadSummary::default();
        if self.phase != Phase::Running {
            return summary;
        }
        let mut previous = std::mem::take(&mut self.services);
        for spec in specs {
            match previous.iter().position(|service| service.name() == spec.name) {
                Some(position) => {
                    let mut service = previous.remove(position);
                    if service.is_removed || service.spec != spec {
                        summary.changed += 1;
                        change_service(&mut service, spec, now);
                    }
                    self.services.push(service);
                }
                None => {
                    summary.added += 1;
                    self.add_service(spec);
                }
            }
        }
        summary.removed = previous.iter().filter(|service| !service.is_removed).count();
        self.keep_until_stopped(previous, now);
        summary
    }

    fn keep_until_stopped(&mut self, removed: Vec<Service>, now: Instant) {
        for mut service in removed {
            service.is_removed = true;
            if let Some(process) = &mut service.process {
                process.request_stop(now);
                service.state = ServiceState::Stopping(AfterStop::StayStopped);
                self.services.push(service);
            }
        }
    }
}

fn change_service(service: &mut Service, spec: ServiceSpec, now: Instant) {
    let stopped_by_user = !service.is_removed
        && matches!(service.state, ServiceState::Stopped | ServiceState::Stopping(AfterStop::StayStopped));
    service.is_removed = false;
    service.spec = spec;
    service.watcher = None;
    service.waits_for_dependents = false;
    service.backoff = Default::default();
    if stopped_by_user {
        return;
    }
    match &mut service.process {
        Some(process) => {
            process.request_stop(now);
            service.state = ServiceState::Stopping(AfterStop::Restart);
        }
        None => service.wait_to_start(),
    }
}
