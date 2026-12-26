//! Writes the output of each service to a file of its own, with a limit on its size.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use crate::log_buffer::LogLine;
use crate::supervisor::LogSource;

#[cfg(test)]
mod tests;

/// A full file becomes `NAME.log.1`, so each service uses at most twice this much.
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

pub struct LogFiles {
    directory: PathBuf,
    max_bytes: u64,
    files: BTreeMap<String, LogFile>,
}

struct LogFile {
    writer: BufWriter<File>,
    bytes: u64,
}

impl LogFiles {
    pub fn create(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        Ok(Self { directory, max_bytes: MAX_FILE_BYTES, files: BTreeMap::new() })
    }

    pub fn write(&mut self, lines: &[LogLine]) -> io::Result<()> {
        for line in lines {
            self.write_line(line)?;
        }
        for file in self.files.values_mut() {
            file.writer.flush()?;
        }
        Ok(())
    }

    fn write_line(&mut self, line: &LogLine) -> io::Result<()> {
        let name = line.service.to_string();
        let marker = match line.source {
            LogSource::Service => "",
            LogSource::Supervisor => "-- ",
        };
        let text = format!("{marker}{}\n", line.text);
        let bytes = text.len() as u64;
        if self.files.get(&name).is_some_and(|file| file.bytes + bytes > self.max_bytes) {
            self.files.remove(&name);
            fs::rename(self.path(&name), self.directory.join(format!("{name}.log.1")))?;
        }
        if !self.files.contains_key(&name) {
            let file = self.open(&name)?;
            self.files.insert(name.clone(), file);
        }
        if let Some(file) = self.files.get_mut(&name) {
            file.writer.write_all(text.as_bytes())?;
            file.bytes += bytes;
        }
        Ok(())
    }

    fn open(&self, name: &str) -> io::Result<LogFile> {
        let file = private(OpenOptions::new().create(true).append(true)).open(self.path(name))?;
        let bytes = file.metadata()?.len();
        Ok(LogFile { writer: BufWriter::new(file), bytes })
    }

    /// A service name has no characters that mean something in a path.
    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(format!("{name}.log"))
    }
}

/// The output of a service may hold secrets, so other users cannot read it.
#[cfg(unix)]
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;

    options.mode(0o600)
}

/// On Windows a file inherits the access rules of its folder, and a profile is closed to other users.
#[cfg(windows)]
fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    options
}
