//! The command `sim`. See README.md.
//!
//! ```text
//! words ─> read ─> Request ─> start, stop, play, record: the shell, with the list of programs in `programs`
//!                         └─> all others: `scenario` says each step, the shell does it
//! ```
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "fuzz")]
mod fuzzing;
mod log;
mod programs;
#[cfg(feature = "std")]
pub mod shell;
mod show;
mod words;

#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
pub use log::{last_lines, log};
pub use programs::{List, Process, Stat, has_noticed, name, running, sockets};
pub use show::{can_be_seen, json_or_text, unique_names};
pub use words::{Options, Request, help, read};
