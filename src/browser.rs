use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;

const OPENER: &str = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };

/// Opens a page in the browser of the user. The browser is not a service: it gets a process
/// group of its own and stays open when the program ends.
pub fn open(url: &str) -> io::Result<()> {
    let mut opener = Command::new(OPENER)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("{OPENER}: {error}")))?;
    // Somebody has to wait for the opener, or it stays in the process table.
    thread::Builder::new().name("browser".to_string()).spawn(move || opener.wait())?;
    Ok(())
}
