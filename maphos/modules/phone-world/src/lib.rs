//! The phone and the made-up world together. Only for tests. See README.md.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

#[cfg(feature = "fuzz")]
mod fuzzing;

#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
