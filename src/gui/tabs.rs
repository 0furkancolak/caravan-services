//! The logs that are open in the drawer.

use crate::session::LogChoice;
use crate::supervisor::ServiceId;

#[cfg(test)]
mod tests;

/// Walking over the map with the keys would leave a tab behind for every service on the way.
/// So the tab of a service that was only passed is replaced by the next one.
pub struct Tabs {
    kept: Vec<ServiceId>,
    preview: Option<ServiceId>,
    active: LogChoice,
}

impl Tabs {
    pub fn new() -> Self {
        Self { kept: Vec::new(), preview: None, active: LogChoice::All }
    }

    pub fn active(&self) -> LogChoice {
        self.active
    }

    /// The service tabs from left to right.
    pub fn services(&self) -> impl Iterator<Item = ServiceId> {
        self.kept.iter().copied().chain(self.preview)
    }

    pub fn is_preview(&self, id: ServiceId) -> bool {
        self.preview == Some(id)
    }

    pub fn show(&mut self, choice: LogChoice) {
        self.active = choice;
    }

    pub fn preview(&mut self, id: ServiceId) {
        if !self.kept.contains(&id) {
            self.preview = Some(id);
        }
        self.active = LogChoice::Service(id);
    }

    pub fn keep(&mut self, id: ServiceId) {
        if self.is_preview(id) {
            self.preview = None;
        }
        if !self.kept.contains(&id) {
            self.kept.push(id);
        }
        self.active = LogChoice::Service(id);
    }

    /// The neighbor to the left takes over, or the combined log.
    pub fn close(&mut self, id: ServiceId) {
        let services: Vec<ServiceId> = self.services().collect();
        let Some(position) = services.iter().position(|open| *open == id) else { return };
        if self.active == LogChoice::Service(id) {
            let left = position.checked_sub(1).map(|left| services[left]);
            self.active = left.map_or(LogChoice::All, LogChoice::Service);
        }
        self.kept.retain(|open| *open != id);
        self.preview = self.preview.filter(|open| *open != id);
    }

    pub fn show_next(&mut self) {
        let all = self.all();
        self.active = all[(self.active_position() + 1) % all.len()];
    }

    pub fn active_position(&self) -> usize {
        self.all().iter().position(|choice| *choice == self.active).unwrap_or(0)
    }

    fn all(&self) -> Vec<LogChoice> {
        let services = self.services().map(LogChoice::Service);
        [LogChoice::All, LogChoice::History].into_iter().chain(services).collect()
    }

    /// A reload can remove services.
    pub fn close_missing(&mut self, exists: impl Fn(ServiceId) -> bool) {
        let missing: Vec<ServiceId> = self.services().filter(|id| !exists(*id)).collect();
        for id in missing {
            self.close(id);
        }
    }
}
