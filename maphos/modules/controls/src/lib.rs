//! The window that controls the made-up world. See README.md.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "fuzz")]
mod fuzzing;
mod page;
#[cfg(feature = "std")]
pub mod shell;

#[cfg(feature = "fuzz")]
pub use fuzzing::{fuzz, fuzz_with};

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{MAX_TEXT, WallTime};
use screen_program::{App, Event, EventOf};
use sim_api::{
    Fault, FaultKind, FaultOn, SetClock, Situation, WorldCommand, WorldDone, WorldProtocol,
    WorldReport,
};
use ui::Element;

/// Everything the controls remember by themselves. All else is what the world has told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controls {
    /// How everything is. `None` without a connection.
    shown: Option<Situation>,
    /// What people will text.
    text: String,
    /// Why the last thing didn't work.
    notice: Option<String>,
    /// How requests will go wrong, and whether only once.
    kind: FaultKind,
    once: bool,
    /// The clock is to be set by so many hours, as soon as the world has said what time it is.
    set_by: Option<i8>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            shown: None,
            text: String::new(),
            notice: None,
            kind: FaultKind::Fails,
            once: true,
            set_by: None,
        }
    }
}

/// What can be done here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Tell the world this.
    Tell(WorldCommand),
    /// Set the clock so many hours later, or earlier.
    SetBy(i8),
    /// The text was changed to this.
    Text(String),
    /// Faults are of this kind from now on.
    Kind(FaultKind),
    /// And happen once, or until they are removed.
    Once(bool),
    /// Let these requests go wrong.
    Fault(FaultOn),
}

impl App for Controls {
    type Action = Action;
    type Protocol = WorldProtocol;

    fn is_connected(&self) -> bool {
        self.shown.is_some()
    }

    fn view(&self) -> Element<Action> {
        page::view(self)
    }

    fn step(&mut self, event: EventOf<Self>) -> Vec<WorldCommand> {
        match event {
            Event::Connected => return Vec::from([WorldCommand::Watch]),
            Event::Lost => {
                self.shown = None;
                self.set_by = None;
            }
            Event::Reported(WorldReport::Situation(now)) => self.shown = Some(now),
            // What came of it is in the situation. This is for those who record.
            Event::Reported(WorldReport::Did { .. }) => {}
            Event::Answered { request, answer } => match answer {
                Ok(WorldDone::Situation(now)) => {
                    let to = self.set_by.take().and_then(|by| later(now.clock, by));
                    self.shown = Some(now);
                    return to.map(WorldCommand::SetClock).into_iter().collect();
                }
                Ok(_) => {
                    if matches!(request, WorldCommand::TextFrom { body, .. } if body == self.text) {
                        self.text.clear();
                    }
                }
                Err(why) => self.notice = Some(format!("That didn't work: {why}")),
            },
            Event::Unanswered { .. } => {
                self.set_by = None;
                self.notice = Some("That didn't work: the world gave no answer".into());
            }
            Event::Did(action) => return self.did(action),
        }
        Vec::new()
    }
}

impl Controls {
    fn did(&mut self, action: Action) -> Vec<WorldCommand> {
        let command = match action {
            Action::Tell(command) => command,
            Action::Fault(on) => WorldCommand::Fault(Fault {
                on,
                kind: self.kind,
                times: self.once.then_some(1),
            }),
            // With the laptop's clock, what is shown may be a minute old.
            Action::SetBy(hours) => {
                self.set_by = Some(hours);
                WorldCommand::Situation
            }
            Action::Text(text) => {
                self.text = text.chars().take(MAX_TEXT).collect();
                return Vec::new();
            }
            Action::Kind(kind) => {
                self.kind = kind;
                return Vec::new();
            }
            Action::Once(once) => {
                self.once = once;
                return Vec::new();
            }
        };
        self.notice = None;
        Vec::from([command])
    }
}

/// `None` if the calendar ends before.
fn later(clock: WallTime, hours: i8) -> Option<SetClock> {
    let to = clock.utc_ms() + i64::from(hours) * 3_600_000;
    let to = WallTime::new(to, clock.offset_minutes()).ok()?;
    Some(SetClock::Exactly(to))
}
