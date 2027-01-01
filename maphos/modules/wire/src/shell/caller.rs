//! Asking a program something, and waiting for the answer. For `sim`.
use super::{RETRY, socket};
use crate::{
    Busy, Counts, Hello, Line, LineOf, Lines, Protocol, Running, Unreadable, WhyBusy, decode,
    encode, quiet,
};
use std::borrow::ToOwned;
use std::collections::VecDeque;
use std::fmt;
use std::format;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::string::String;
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
    come: VecDeque<Result<Vec<u8>, Unreadable>>,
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
                return line.map_err(CallError::Unreadable);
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
            self.come
                .extend(self.lines.push(buffer.get(..n).unwrap_or(&[])));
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

/// One silent program must not take the time of the others, so each gets at most this long to tell its counts.
const TURN: Duration = Duration::from_secs(1);

/// Waits until a set of programs is quiet. Keeps its connections, so waiting often is cheap.
#[derive(Debug)]
pub struct Quiet {
    asker: String,
    running: Vec<Running>,
    /// For each of them where to ask, and the connection if there is one.
    asked: Vec<(PathBuf, Option<Caller>)>,
}

impl Quiet {
    /// `programs` are those that should run now, each with a socket it listens on. All others are ignored.
    ///
    /// When a program was stopped, others may need a moment to notice, and this doesn't wait for it.
    pub fn new(asker: &str, programs: impl IntoIterator<Item = (Running, PathBuf)>) -> Self {
        let (running, asked) = programs
            .into_iter()
            .map(|(program, path)| (program, (path, None)))
            .unzip();
        Self {
            asker: asker.to_owned(),
            running,
            asked,
        }
    }

    /// Asks again and again. After `wait` it gives up and says who is busy, and why: as seen in the last round that
    /// was complete, as in one that ran out of time everybody would seem silent.
    pub fn wait(&mut self, wait: Duration) -> Result<(), Vec<Busy>> {
        let end = Instant::now() + wait;
        let mut last: Option<(Vec<Counts>, Vec<Busy>)> = None;
        loop {
            let now = match self.round(end) {
                Ok(now) => now,
                Err(silent) => return Err(last.map_or_else(|| std::vec![silent], |(_, busy)| busy)),
            };
            let busy = match &last {
                Some((before, _)) => {
                    let busy = quiet(&self.running, before, &now);
                    if busy.is_empty() {
                        return Ok(());
                    }
                    busy
                }
                None => {
                    // One round can't say that it is quiet, but it can say who is behind.
                    let busy = quiet(&self.running, &now, &now);
                    if busy.is_empty() {
                        quiet(&self.running, &[], &now)
                    } else {
                        busy
                    }
                }
            };
            if Instant::now() >= end {
                return Err(busy);
            }
            last = Some((now, busy));
            // Only to leave the processor to those who work. What counts is the rule.
            thread::sleep(Duration::from_micros(200));
        }
    }

    /// Asks everybody once. Who doesn't answer isn't in the result. The error is for when the time is over before
    /// everybody had a full turn, and says who was asked last.
    fn round(&mut self, end: Instant) -> Result<Vec<Counts>, Busy> {
        let mut all = Vec::new();
        for (program, (path, caller)) in self.running.iter().zip(&mut self.asked) {
            let turn = end.saturating_duration_since(Instant::now()).min(TURN);
            if caller.is_none() {
                *caller = Caller::connect(&self.asker, path, Duration::ZERO).ok();
            }
            match caller.as_mut().map(|caller| caller.counts(turn)) {
                // The name it was asked by, in case it calls itself something else.
                Some(Ok(counts)) => all.push(Counts {
                    program: program.program.clone(),
                    ..counts
                }),
                other => {
                    // A late answer must not be taken for one to the next question.
                    *caller = None;
                    if matches!(other, Some(Err(CallError::TooLate))) && turn < TURN {
                        return Err(Busy {
                            program: program.program.clone(),
                            why: WhyBusy::Silent,
                        });
                    }
                }
            }
        }
        Ok(all)
    }
}
