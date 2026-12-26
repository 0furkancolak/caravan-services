//! Asks the job object of each service.

use std::collections::BTreeMap;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

use super::Usage;
use crate::process::find_job;

/// Processor time is only known as a sum, so its use is the growth since the last look.
pub struct Sampler {
    last_looks: BTreeMap<u32, (Instant, Duration)>,
}

impl Sampler {
    pub fn new() -> Self {
        Self { last_looks: BTreeMap::new() }
    }

    pub fn sample(&mut self, groups: &[u32]) -> BTreeMap<u32, Usage> {
        self.last_looks.retain(|group, _| groups.contains(group));
        groups.iter().map(|group| (*group, self.measure(*group).unwrap_or_default())).collect()
    }

    fn measure(&mut self, group: u32) -> Option<Usage> {
        let job = find_job(group)?;
        let look = (Instant::now(), job.processor_time().ok()?);
        let last_look = self.last_looks.insert(group, look);
        Some(Usage {
            cpu_percent: last_look.map_or(0., |last_look| cpu_percent(last_look, look)),
            memory_bytes: job.process_ids().ok()?.into_iter().filter_map(|id| memory_of(id).ok()).sum(),
        })
    }
}

fn cpu_percent((last_time, last_sum): (Instant, Duration), (time, sum): (Instant, Duration)) -> f32 {
    let elapsed = time.duration_since(last_time).as_secs_f32();
    if elapsed == 0. { 0. } else { sum.saturating_sub(last_sum).as_secs_f32() / elapsed * 100. }
}

fn memory_of(process: u32) -> io::Result<u64> {
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the new handle belongs to nobody else, and the pointer and the size describe `memory`.
    let result = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = OwnedHandle::from_raw_handle(handle);
        K32GetProcessMemoryInfo(process.as_raw_handle(), &mut memory, size)
    };
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(memory.WorkingSetSize as u64) }
}
