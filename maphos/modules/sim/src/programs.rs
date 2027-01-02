//! Which programs there are, and which of them should run.
use crate::Options;
use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use scenario::Program;
use serde::{Deserialize, Serialize};
use wire::{Counts, Running};

/// What a program calls itself: in its log, in its counts, and as the first word of its command line.
pub fn name(program: Program) -> &'static str {
    match program {
        Program::World => "world",
        Program::Phone => "phone",
        Program::Screen => "test-screen",
        Program::Controls => "controls",
    }
}

/// The sockets it listens on. The last one is for `sim`.
pub fn sockets(program: Program) -> &'static [&'static str] {
    match program {
        Program::World => &["device", "world"],
        Program::Phone => &["phone"],
        Program::Screen => &["screen"],
        Program::Controls => &["controls"],
    }
}

/// For [`wire::quiet`].
pub fn running(program: Program) -> Running {
    Running::new(name(program), sockets(program))
}

/// Whether none of the other programs still has a connection to one that was killed. `None` stands for one that runs but doesn't
/// say, and so perhaps hasn't noticed.
pub fn has_noticed(killed: Program, others: &[Option<Counts>]) -> bool {
    let knows = |with: &str| with == name(killed) || sockets(killed).contains(&with);
    others.iter().all(|counts| match counts {
        Some(counts) => !counts.links.iter().any(|link| knows(&link.with)),
        None => false,
    })
}

/// A process, so that another one that gets its number later isn't taken for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    /// Its number.
    pub pid: u32,
    /// When it began, by the clock of the kernel.
    pub began: u64,
}

/// What `/proc/<pid>/stat` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    /// When it began.
    pub began: u64,
    /// Whether it still does anything. Somebody may still have to ask how it ended, but it holds no files or sockets any more.
    pub alive: bool,
}

impl Stat {
    /// From the text of the file. The name of the program in it can have blanks and `)`.
    pub fn read(text: &str) -> Option<Self> {
        let (_, rest) = text.rsplit_once(')')?;
        let mut fields = rest.split_ascii_whitespace();
        let state = fields.next()?;
        // Field 20 and 22 of `man proc_pid_stat`. The state is the third.
        let threads: u32 = fields.nth(16)?.parse().ok()?;
        let began = fields.nth(1)?.parse().ok()?;
        // The first thread can be gone while others still hold the sockets.
        let alive = !matches!(state, "Z" | "X") || threads > 1;
        Some(Self { began, alive })
    }
}

/// The programs of an instance that should run. Kept in `run/programs.json`, and only `sim` changes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    /// What `start` was told, for starting one of them again.
    pub options: Options,
    /// By their names. What was killed by command isn't here.
    pub running: BTreeMap<String, Process>,
}

impl List {
    /// Those that should run, in the order of [`Program::ALL`].
    pub fn programs(&self) -> Vec<(Program, Process)> {
        let all = Program::ALL.into_iter();
        all.filter_map(|program| Some((program, *self.running.get(name(program))?)))
            .collect()
    }

    /// This program should run from now on, or with `None` not any more.
    pub fn set(&mut self, program: Program, process: Option<Process>) {
        match process {
            Some(process) => _ = self.running.insert(name(program).to_owned(), process),
            None => _ = self.running.remove(name(program)),
        }
    }
}
