use super::*;

#[cfg(unix)]
#[test]
fn measures_a_whole_process_group() {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    let script = "sh -c 'while true; do :; done' & wait";
    let mut child = Command::new("/bin/sh").args(["-c", script]).process_group(0).spawn().unwrap();
    let group = child.id();
    let mut sampler = platform::Sampler::new();
    sampler.sample(&[group]);
    thread::sleep(Duration::from_millis(500));
    let usage = sampler.sample(&[group])[&group];
    let by_ps = ps::Sampler::new().sample(&[group])[&group];
    nix::sys::signal::killpg(nix::unistd::Pid::from_raw(group.cast_signed()), nix::sys::signal::SIGKILL)
        .unwrap();
    child.wait().unwrap();
    assert!(usage.cpu_percent > 10., "{usage:?}");
    assert!(usage.memory_bytes > 0 && by_ps.memory_bytes > 0, "{usage:?} {by_ps:?}");
}

#[cfg(unix)]
#[test]
fn adds_up_the_lines_of_ps() {
    let usage = ps::parse("  12  2048  1.5\n  12  1024 10.0\n   7   10  9.0\nbroken\n", &[12, 99]);
    assert_eq!(usage[&12], Usage { cpu_percent: 11.5, memory_bytes: 3 * MEGABYTE });
    assert_eq!(usage[&99], Usage::default());
    assert_eq!(usage[&12].describe(), "12% cpu, 3 MB");
}

#[test]
fn history_keeps_the_newest_samples() {
    let mut history = UsageHistory::default();
    for number in 0..=MAX_SAMPLES as u64 {
        history.push(Usage { cpu_percent: 0., memory_bytes: number });
    }
    assert_eq!(history.samples.len(), MAX_SAMPLES);
    assert_eq!(history.latest().unwrap().memory_bytes, MAX_SAMPLES as u64);
}

#[cfg(windows)]
#[test]
fn measures_a_whole_job() {
    use std::process::Command;

    use crate::process::ProcessGroup;

    let mut command = Command::new("sh");
    command.args(["-c", "sh -c 'while true; do :; done' & wait"]);
    let (mut child, group) = ProcessGroup::spawn(&mut command).unwrap();
    let mut sampler = platform::Sampler::new();
    sampler.sample(&[child.id()]);
    thread::sleep(Duration::from_secs(2));
    let usage = sampler.sample(&[child.id()])[&child.id()];
    group.kill();
    child.wait().unwrap();
    assert!(usage.cpu_percent > 10. && usage.memory_bytes > 0, "{usage:?}");
    assert_eq!(sampler.sample(&[0])[&0], Usage::default());
}
