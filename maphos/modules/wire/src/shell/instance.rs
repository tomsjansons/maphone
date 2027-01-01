//! The folder of an instance, and the log in it.
use crate::LogLine;
use serde::Serialize;
use std::fs::{File, OpenOptions, create_dir_all};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::time::{SystemTime, UNIX_EPOCH};

/// One phone with its world. See "Programs and sockets" in `maphos/README.md`.
#[derive(Clone, Debug)]
pub struct Instance(PathBuf);

impl Instance {
    /// Makes the folder and those inside it, if they aren't there.
    pub fn open(folder: impl Into<PathBuf>) -> io::Result<Self> {
        let folder = folder.into();
        for inner in ["data", "run", "log"] {
            create_dir_all(folder.join(inner))?;
        }
        Ok(Self(folder))
    }

    /// The folder itself.
    pub fn folder(&self) -> &Path {
        &self.0
    }

    /// The phone's own data.
    pub fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// The socket `device`, `world`, `phone`, `screen` or `controls`.
    pub fn socket(&self, name: &str) -> PathBuf {
        self.0.join("run").join(std::format!("{name}.sock"))
    }

    /// The log of a program.
    pub fn log(&self, program: &str) -> PathBuf {
        self.0.join("log").join(std::format!("{program}.jsonl"))
    }
}

/// Writes `log/<program>.jsonl`. Goes on behind what is already there.
#[derive(Debug)]
pub struct Log {
    program: String,
    file: File,
}

impl Log {
    /// Opens the log of a program.
    pub fn open(instance: &Instance, program: &str) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(instance.log(program))?;
        Ok(Self {
            program: program.to_string(),
            file,
        })
    }

    /// Writes one line. `event` is the kind in one word, `at` the made-up time if it is known.
    pub fn write(
        &mut self,
        at: Option<u64>,
        event: &str,
        detail: &impl Serialize,
    ) -> io::Result<()> {
        let line = LogLine {
            real_ms: real_ms(),
            at,
            program: self.program.clone(),
            event: event.to_string(),
            detail: serde_json::to_value(detail)?,
        };
        let mut bytes = serde_json::to_vec(&line)?;
        bytes.push(b'\n');
        self.file.write_all(&bytes)
    }
}

fn real_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| u64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}
