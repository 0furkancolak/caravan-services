//! Asks `lsof`, which every Mac has.

use std::process::{Command, Stdio};

use super::PortOwner;

pub fn find(port: u16) -> Option<PortOwner> {
    let output = Command::new("lsof")
        .args(["-nP", "-sTCP:LISTEN", "-Fpc"])
        .arg(format!("-iTCP:{port}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

/// Each line starts with a letter that says what follows: `p` a process id, `c` a command name.
pub fn parse(output: &str) -> Option<PortOwner> {
    let field = |letter: char| output.lines().find_map(|line| line.strip_prefix(letter));
    Some(PortOwner { name: field('c')?.to_string(), process_id: field('p')?.parse().ok()? })
}
