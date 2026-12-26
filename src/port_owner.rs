//! Finds the process that listens on a port, to name it when a service cannot use the port.

use std::fmt;

#[cfg(target_os = "linux")]
mod linux;
/// The tests read its answers on the other systems too.
#[cfg(any(test, target_os = "macos"))]
mod lsof;
#[cfg(any(test, windows))]
mod netstat;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use lsof as platform;
#[cfg(windows)]
use netstat as platform;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortOwner {
    pub name: String,
    pub process_id: u32,
}

impl fmt::Display for PortOwner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (process {})", self.name, self.process_id)
    }
}

/// `None` also when the process belongs to another user, which hides it from us.
pub fn find(port: u16) -> Option<PortOwner> {
    platform::find(port)
}
