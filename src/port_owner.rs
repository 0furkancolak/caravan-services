//! Finds the process that listens on a port, to name it when a service cannot use the port.

use std::fmt;

#[cfg(target_os = "linux")]
#[path = "port_owner/linux.rs"]
mod platform;
#[cfg(not(target_os = "linux"))]
#[path = "port_owner/lsof.rs"]
mod platform;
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
