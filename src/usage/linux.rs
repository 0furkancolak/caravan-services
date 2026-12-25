//! Reads `/proc`.

use std::collections::BTreeMap;
use std::fs;
use std::time::Instant;

use super::Usage;

/// The kernel gives times to programs in this unit on every architecture we build for.
const TICKS_PER_SECOND: f32 = 100.;
/// Positions in `/proc/PID/stat`, counted from the field after the command name.
const GROUP: usize = 2;
const USER_TIME: usize = 11;
const SYSTEM_TIME: usize = 12;

pub struct Sampler {
    /// Ticks used by each process at the last sample, and when that was.
    previous: Option<(Instant, BTreeMap<u32, u64>)>,
}

impl Sampler {
    pub fn new() -> Self {
        Self { previous: None }
    }

    pub fn sample(&mut self, groups: &[u32]) -> BTreeMap<u32, Usage> {
        let now = Instant::now();
        let mut usage: BTreeMap<u32, Usage> = groups.iter().map(|group| (*group, Usage::default())).collect();
        let mut ticks_by_process = BTreeMap::new();
        for process in processes() {
            let Some(usage) = usage.get_mut(&process.group) else { continue };
            usage.memory_bytes += memory_bytes(process.id);
            usage.cpu_percent += self.cpu_percent(&process, now);
            ticks_by_process.insert(process.id, process.ticks);
        }
        self.previous = Some((now, ticks_by_process));
        usage
    }

    fn cpu_percent(&self, process: &Process, now: Instant) -> f32 {
        let Some((then, ticks)) = &self.previous else { return 0. };
        // A new process has used all its time since the last sample.
        let before = ticks.get(&process.id).copied().unwrap_or_default();
        let used = process.ticks.saturating_sub(before) as f32 / TICKS_PER_SECOND;
        100. * used / now.duration_since(*then).as_secs_f32().max(f32::EPSILON)
    }
}

struct Process {
    id: u32,
    group: u32,
    ticks: u64,
}

fn processes() -> Vec<Process> {
    let Ok(entries) = fs::read_dir("/proc") else { return Vec::new() };
    let ids = entries.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    ids.filter_map(|id| parse_stat(id, &fs::read_to_string(format!("/proc/{id}/stat")).ok()?)).collect()
}

fn parse_stat(id: u32, stat: &str) -> Option<Process> {
    // The command name comes before and may itself hold spaces and brackets.
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let time = |position: usize| fields.get(position)?.parse::<u64>().ok();
    Some(Process {
        id,
        group: fields.get(GROUP)?.parse().ok()?,
        ticks: time(USER_TIME)? + time(SYSTEM_TIME)?,
    })
}

fn memory_bytes(process_id: u32) -> u64 {
    let status = fs::read_to_string(format!("/proc/{process_id}/status")).unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let kilobytes = line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok());
    kilobytes.unwrap_or_default() * 1024
}
