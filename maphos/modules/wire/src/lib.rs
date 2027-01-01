//! Messages as lines of JSON, and when all is quiet. See README.md.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod chance;
mod counts;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod lines;
mod message;
#[cfg(feature = "std")]
pub mod shell;

pub use counts::{Busy, Counts, LinkCounts, Running, WhyBusy, quiet};
#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
pub use lines::{Lines, MAX_LINE};
pub use message::{
    Hello, Line, LineOf, LogLine, Message, MessageOf, Protocol, Unreadable, decode, encode, id_of,
};
