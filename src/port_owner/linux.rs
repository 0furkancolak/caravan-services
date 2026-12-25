//! Reads `/proc`: first the socket that listens on the port, then the process that holds it.

use std::fs;
use std::path::Path;

use super::PortOwner;

const SOCKET_TABLES: [&str; 2] = ["/proc/net/tcp", "/proc/net/tcp6"];
const LISTENING: &str = "0A";
/// Positions in a line of a socket table.
const LOCAL_ADDRESS: usize = 1;
const STATE: usize = 3;
const INODE: usize = 9;

pub fn find(port: u16) -> Option<PortOwner> {
    let inodes: Vec<String> = SOCKET_TABLES
        .iter()
        .filter_map(|table| fs::read_to_string(table).ok())
        .flat_map(|table| listening_inodes(&table, port))
        .collect();
    let links: Vec<String> = inodes.iter().map(|inode| format!("socket:[{inode}]")).collect();
    fs::read_dir("/proc").ok()?.flatten().find_map(|entry| {
        let process_id = entry.file_name().to_str()?.parse().ok()?;
        if !holds_socket(&entry.path(), &links) {
            return None;
        }
        let name = fs::read_to_string(entry.path().join("comm")).ok()?.trim().to_string();
        Some(PortOwner { name, process_id })
    })
}

fn listening_inodes(table: &str, port: u16) -> Vec<String> {
    let suffix = format!(":{port:04X}");
    let matching = table.lines().filter_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let is_match = fields.get(LOCAL_ADDRESS)?.ends_with(&suffix) && *fields.get(STATE)? == LISTENING;
        is_match.then(|| fields.get(INODE).map(|inode| inode.to_string())).flatten()
    });
    matching.collect()
}

fn holds_socket(process: &Path, links: &[String]) -> bool {
    let Ok(descriptors) = fs::read_dir(process.join("fd")) else { return false };
    descriptors
        .flatten()
        .filter_map(|descriptor| fs::read_link(descriptor.path()).ok())
        .any(|target| links.iter().any(|link| target.as_os_str() == link.as_str()))
}
