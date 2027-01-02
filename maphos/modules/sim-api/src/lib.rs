//! Messages that control the simulator: to the world, to a screen, and their replies. See README.md.
//!
//! Both replies are `Result`s, and both sides of it can be shown to people as they are.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

mod screen;
mod world;

pub use screen::{
    Border, BrokenRule, Color, Key, Node, NodeId, Paint, Rect, Role, ScreenCommand, ScreenDone,
    ScreenProblem, ScreenReport, Screenshot, Style, Target, Tree,
};
pub use wire::{Busy, Counts, LogLine};
pub use world::{
    ClockMode, Coverage, Fault, FaultKind, FaultOn, FromPhone, Live, MAX_SHOWN_TEXTS, OtherSide,
    Person, SetClock, Situation, Who, WorldCommand, WorldDone, WorldProblem, WorldReport,
};

/// The language of `world.sock`.
#[derive(Clone, Copy, Debug)]
pub enum WorldProtocol {}

impl wire::Protocol for WorldProtocol {
    type Request = WorldCommand;
    type Answer = Result<WorldDone, WorldProblem>;
    /// Comes after [`WorldCommand::Watch`].
    type Report = WorldReport;
}

/// The language of `screen.sock` and `controls.sock`.
#[derive(Clone, Copy, Debug)]
pub enum ScreenProtocol {}

impl wire::Protocol for ScreenProtocol {
    type Request = ScreenCommand;
    type Answer = Result<ScreenDone, ScreenProblem>;
    /// Comes after [`ScreenCommand::Watch`].
    type Report = ScreenReport;
}
