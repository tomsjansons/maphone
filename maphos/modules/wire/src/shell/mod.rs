//! The Unix sockets, for all programs. Behind the feature `std`.
//!
//! [`Hub`] is for programs that run and talk to others. [`Caller`] is for `sim`, which asks something and waits.
//! [`Quiet`] waits until nobody is busy. [`Instance`] knows the files, [`Log`] writes what happened.
mod caller;
mod hub;
mod instance;
mod socket;

pub use caller::{CallError, Caller, Quiet};
pub use hub::{Event, Hub, LinkId, NotSent, Port, What};
pub use instance::{Instance, Log};

use std::time::Duration;

/// How long to wait before trying to connect again.
pub const RETRY: Duration = Duration::from_millis(20);
/// A peer that takes nothing for this long is cut off.
pub const SLOW: Duration = Duration::from_secs(5);
/// A peer that leaves more than this many bytes unread is cut off.
pub const MAX_QUEUE: usize = 32 * 1024 * 1024;
