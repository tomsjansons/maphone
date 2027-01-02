//! The language of `sim` and of scenario files, and how one is played, judged and recorded. See README.md.
//!
//! ```text
//! text ─> read ─> lines ─> Run::step(event) ─> what was done, and what to do next
//! what is heard ─> Recording ─> Recorder ─> text
//! ```
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

mod closest;
mod command;
mod expect;
mod find;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod guide;
mod read;
mod record;
mod recording;
mod run;
mod times;
mod words;

pub use closest::meant;
pub use command::{Act, Command, DEFAULT_WAIT, Deed, Line, Program, Window, request_word};
pub use expect::{Check, Comparison, Expect, Length, Mismatch, Paints, Shade, Words};
pub use find::Named;
#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
pub use guide::{GUIDE, Usage};
pub use read::{Problem, read};
pub use record::Recorder;
pub use recording::{Heard, Recording, ToDo};
pub use run::{Done, Event, Failed, Next, Run, Told, Turn, Why};
