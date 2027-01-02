//! What every program with a screen has in common. See README.md.
//!
//! ```text
//! messages of the other program ─┐               ┌─> requests to the other program
//! commands of `sim`             ─┼─> Program<A> ─┼─> replies, and reports for who watches
//! mouse and keys of a window    ─┘               └─> a picture, if somebody wants one
//! ```
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "fuzz")]
mod fuzzing;
mod options;
mod program;
#[cfg(feature = "std")]
pub mod shell;
#[cfg(feature = "std")]
mod window;

#[cfg(feature = "fuzz")]
pub use fuzzing::fuzz;
pub use options::Options;
pub use program::{Outcome, Program, Reply};

use alloc::vec::Vec;
use ui::Element;
use wire::Protocol;

/// What is special about one program: what it knows, what it shows, and what it asks for. All of it is pure.
pub trait App {
    /// What can be done on its screen.
    type Action: Clone;
    /// What is spoken with the other program, which listens.
    type Protocol: Protocol<Request: Clone>;

    /// Whether the screen is lit. If not, it is black, and there is nothing to tap.
    fn is_on(&self) -> bool {
        true
    }

    /// Whether it has from the other program what it shows. If not, and nothing can be tapped, that is the reason given.
    fn is_connected(&self) -> bool {
        true
    }

    /// Everything on the screen.
    fn view(&self) -> Element<Self::Action>;

    /// Something happened. Says what to ask the other program.
    fn step(&mut self, event: EventOf<Self>) -> Vec<RequestOf<Self>>;

    /// Somebody pressed the power button. `None` if there is none. Without a connection it does nothing.
    fn power(&mut self) -> Option<Vec<RequestOf<Self>>> {
        None
    }
}

/// What can be asked of the other program.
pub type RequestOf<A> = <<A as App>::Protocol as Protocol>::Request;
/// An [`Event`] of this app.
pub type EventOf<A> = Event<
    <A as App>::Action,
    RequestOf<A>,
    <<A as App>::Protocol as Protocol>::Answer,
    <<A as App>::Protocol as Protocol>::Report,
>;

/// What an [`App`] hears of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event<D, Q, A, R> {
    /// The other program is there.
    Connected,
    /// It is gone. What was asked and not answered never will be.
    Lost,
    /// It tells something.
    Reported(R),
    /// It answers.
    Answered {
        /// What it was asked.
        request: Q,
        /// What it says.
        answer: A,
    },
    /// This was asked, and no answer will come: one of the two programs can't read what the other one wrote, or it is too long
    /// for a line.
    Unanswered {
        /// What was asked.
        request: Q,
    },
    /// The user did this on the screen.
    Did(D),
}
