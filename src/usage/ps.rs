//! Asks `ps`, whose CPU value on macOS covers the last seconds.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use super::Usage;

pub struct Sampler;

impl Sampler {
    pub fn new() -> Self {
        Self
    }

    pub fn sample(&mut self, groups: &[u32]) -> BTreeMap<u32, Usage> {
        let output = Command::new("ps")
            .args(["-axo", "pgid=,rss=,pcpu="])
            // Other languages write the decimals after a comma.
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let text = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
        parse(&text.unwrap_or_default(), groups)
    }
}

pub fn parse(output: &str, groups: &[u32]) -> BTreeMap<u32, Usage> {
    let mut usage: BTreeMap<u32, Usage> = groups.iter().map(|group| (*group, Usage::default())).collect();
    for line in output.lines() {
        let Some((group, kilobytes, cpu_percent)) = parse_line(line) else { continue };
        if let Some(usage) = usage.get_mut(&group) {
            usage.memory_bytes += kilobytes * 1024;
            usage.cpu_percent += cpu_percent;
        }
    }
    usage
}

fn parse_line(line: &str) -> Option<(u32, u64, f32)> {
    let mut fields = line.split_whitespace();
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}
