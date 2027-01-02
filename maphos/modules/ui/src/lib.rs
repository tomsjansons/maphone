//! A tree of elements, where they lie, what a tap means, and pixels. See README.md.
#![no_std]
#![warn(missing_docs)]
extern crate alloc;

mod area;
mod compare;
mod describe;
mod draw;
mod element;
mod frame;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod input;
mod layout;
mod png;
mod reach;
mod rules;
mod text;
mod theme;

pub use compare::{Comparison, Expect, Length, Part, compare};
pub use draw::{Draw, Picture};
pub use element::{
    Align, Element, Size, TextAlign, button, button_with, column, field, heading, list, row,
    spacer, stack, text,
};
pub use frame::{Frame, Screen};
#[cfg(feature = "fuzz")]
pub use fuzzing::{fuzz, fuzz_with};
pub use input::{Input, Key, Tapped, Typed, Ui};
pub use rules::{FINGER, Rule, Violation};
pub use sim_api::Role;
pub use text::Block;
pub use theme::{Theme, Tone};
