//! A picture out, mouse and keys in. See README.md.
#![no_std]
#![warn(missing_docs)]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "fuzz")]
mod fuzzing;
mod input;
#[cfg(feature = "std")]
mod shell;
mod view;

#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
pub use input::{Mouse, Pointer, Press, is_power, key};
#[cfg(feature = "std")]
pub use shell::{Desktop, Error, Event, Look, Next, Program, Waker};
pub use view::{BESIDE, View};
