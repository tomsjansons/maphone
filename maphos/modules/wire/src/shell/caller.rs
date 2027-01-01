//! Asking a program something, and waiting for the answer. For `sim`.
use super::{RETRY, socket};
use crate::{
    Busy, Counts, Hello, Line, LineOf, Lines, Protocol, Unreadable, decode, encode, quiet,
};
use std::borrow::ToOwned;
use std::collections::VecDeque;
use std::fmt;
use std::format;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use std::vec::Vec;

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// Nobody listens there.
    NotThere(String),
    /// None came in time.
    TooLate,
    /// The connection ended.
    Gone,
    /// The request or its answer can't be read or written.
    Unreadable(Unreadable),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotThere(why) => write!(f, "nobody listens: {why}"),
            Self::TooLate => write!(f, "no answer in time"),
            Self::Gone => write!(f, "the program is gone"),
            Self::Unreadable(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for CallError {}

/// One connection that asks one thing after the other. It doesn't count for quiet.
#[derive(Debug)]
pub struct Caller {
    stream: UnixStream,
    lines: Lines,
    come: VecDeque<Vec<u8>>,
    last_id: u64,
}

impl Caller {
    /// Connects, and tries again until `wait` is over. `program` is the caller's own name.
    pub fn connect(program: &str, path: &Path, wait: Duration) -> Result<Self, CallError> {
        static LINKS: AtomicU64 = AtomicU64::new(0);
        let end = Instant::now() + wait;
        let stream = loop {
            match socket::connect(path) {
                Ok(stream) => break stream,
                Err(e) if Instant::now() >= end => {
                    return Err(CallError::NotThere(format!("{}: {e}", path.display())));
                }
                Err(_) => thread::sleep(RETRY.min(end.saturating_duration_since(Instant::now()))),
            }
        };
        let mut caller = Self {
            stream,
            lines: Lines::new(),
            come: VecDeque::new(),
            last_id: 0,
        };
        let number = LINKS.fetch_add(1, Ordering::Relaxed);
        let link = format!("{program}-{}-{number}", std::process::id());
        let hello = Hello {
            program: program.to_owned(),
            link,
            counted: false,
        };
        caller.write(
            &Line::<(), (), ()>::Hello(hello),
            end.max(Instant::now() + RETRY),
        )?;
        Ok(caller)
    }

    /// Asks, and waits for the answer. Reports that come in between are skipped.
    pub fn ask<P: Protocol>(
        &mut self,
        body: P::Request,
        wait: Duration,
    ) -> Result<P::Answer, CallError> {
        let end = Instant::now() + wait;
        self.last_id += 1;
        let asked = self.last_id;
        self.write(&LineOf::<P>::Request { id: asked, body }, end)?;
        loop {
            match self.read::<P>(end)? {
                Line::Answer { id, body } if id == asked => return Ok(body),
                Line::Error { id, error } if id.is_none_or(|id| id == asked) => {
                    return Err(CallError::Unreadable(error));
                }
                _ => {}
            }
        }
    }

    /// Waits for the next report. Answers that come too late are skipped.
    pub fn report<P: Protocol>(&mut self, wait: Duration) -> Result<P::Report, CallError> {
        let end = Instant::now() + wait;
        loop {
            if let Line::Report { body } = self.read::<P>(end)? {
                return Ok(body);
            }
        }
    }

    /// Asks for the counts. Works with every program, whatever else it speaks.
    pub fn counts(&mut self, wait: Duration) -> Result<Counts, CallError> {
        let end = Instant::now() + wait;
        self.write(&Line::<(), (), ()>::AskCounts, end)?;
        loop {
            let line = self.read_line(end)?;
            // Everything else may have any body, so it is skipped without looking.
            if let Ok(Line::Counts(counts)) = decode::<Line<(), (), ()>>(&line) {
                return Ok(counts);
            }
        }
    }

    fn write(&mut self, line: &impl serde::Serialize, end: Instant) -> Result<(), CallError> {
        let line = encode(line).map_err(CallError::Unreadable)?;
        self.stream
            .set_write_timeout(Some(left(end)?))
            .map_err(|_| CallError::Gone)?;
        self.stream.write_all(&line).map_err(|e| problem(&e))
    }

    fn read<P: Protocol>(&mut self, end: Instant) -> Result<LineOf<P>, CallError> {
        decode(&self.read_line(end)?).map_err(CallError::Unreadable)
    }

    fn read_line(&mut self, end: Instant) -> Result<Vec<u8>, CallError> {
        let mut buffer = std::vec![0; 64 * 1024];
        loop {
            if let Some(line) = self.come.pop_front() {
                return Ok(line);
            }
            self.stream
                .set_read_timeout(Some(left(end)?))
                .map_err(|_| CallError::Gone)?;
            let n = match self.stream.read(&mut buffer) {
                Ok(0) => return Err(CallError::Gone),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(problem(&e)),
            };
            for line in self.lines.push(buffer.get(..n).unwrap_or(&[])) {
                self.come.push_back(line.map_err(CallError::Unreadable)?);
            }
        }
    }
}

fn left(end: Instant) -> Result<Duration, CallError> {
    let left = end.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(CallError::TooLate)
    } else {
        Ok(left)
    }
}

fn problem(e: &io::Error) -> CallError {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => CallError::TooLate,
        _ => CallError::Gone,
    }
}

/// Waits until a set of programs is quiet. Keeps its connections, so waiting often is cheap.
#[derive(Debug)]
pub struct Quiet {
    asker: String,
    programs: Vec<(String, PathBuf, Option<Caller>)>,
}

impl Quiet {
    /// `programs` are those that should run now, each with a socket it listens on.
    pub fn new(asker: &str, programs: &[(&str, PathBuf)]) -> Self {
        let programs = programs
            .iter()
            .map(|(name, path)| ((*name).to_string(), path.clone(), None))
            .collect();
        Self {
            asker: asker.to_owned(),
            programs,
        }
    }

    /// Asks again and again. After `wait` it gives up and says who is busy.
    pub fn wait(&mut self, wait: Duration) -> Result<(), Vec<Busy>> {
        let end = Instant::now() + wait;
        let mut before = self.round(end);
        loop {
            let now = self.round(end);
            let names: Vec<&str> = self
                .programs
                .iter()
                .map(|(name, ..)| name.as_str())
                .collect();
            let busy = quiet(&names, &before, &now);
            if busy.is_empty() {
                return Ok(());
            }
            if Instant::now() >= end {
                return Err(busy);
            }
            // Only to leave the processor to those who work. What counts is the rule.
            thread::sleep(Duration::from_micros(200));
            before = now;
        }
    }

    fn round(&mut self, end: Instant) -> Vec<Counts> {
        // One silent program must not take the time of the others.
        let each = end
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(1));
        let mut all = Vec::new();
        for (name, path, caller) in &mut self.programs {
            if caller.is_none() {
                *caller = Caller::connect(&self.asker, path, Duration::ZERO).ok();
            }
            match caller.as_mut().map(|caller| caller.counts(each)) {
                // The name it was asked by, in case it calls itself something else.
                Some(Ok(counts)) => all.push(Counts {
                    program: name.clone(),
                    ..counts
                }),
                _ => *caller = None,
            }
        }
        all
    }
}
