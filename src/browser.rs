use std::io;
use std::process::{Command, Stdio};
use std::thread;

#[cfg(test)]
mod tests;

const OPENER: &str = if cfg!(target_os = "macos") {
    "open"
} else if cfg!(windows) {
    "rundll32"
} else {
    "xdg-open"
};

/// Opens a page in the browser of the user. The browser is not a service: it gets a process
/// group of its own and stays open when the program ends.
pub fn open(url: &str) -> io::Result<()> {
    let mut opener = command(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("{OPENER}: {error}")))?;
    // Somebody has to wait for the opener, or it stays in the process table.
    thread::Builder::new().name("browser".to_string()).spawn(move || opener.wait())?;
    Ok(())
}

#[cfg(unix)]
fn command(url: &str) -> Command {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new(OPENER);
    command.arg(url).process_group(0);
    command
}

/// `start` would need `cmd`, which gives a meaning to the `&` in an address.
#[cfg(windows)]
fn command(url: &str) -> Command {
    let mut command = Command::new(OPENER);
    command.args(["url.dll,FileProtocolHandler", url]);
    command
}
