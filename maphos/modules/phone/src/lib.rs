//! The phone service: calls, texts, devices, and what screens show. See README.md.
//!
//! ```text
//! Phone::new(what was kept) ─> step(event) ─> effects
//! ```
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod calls;
mod devices;
#[cfg(feature = "fuzz")]
mod fuzzing;
#[cfg(feature = "std")]
pub mod shell;
mod show;
mod texts;

#[cfg(feature = "fuzz")]
pub use fuzzing::{choose_ask, fuzz};
pub use texts::{DeviceText, Text};

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{
    Answered, Battery, Device, Millis, Network, PhoneNumber, Reported, Request, WallTime,
};
use phone_api::{Action, Ask, Contact, Problem, ProblemId, Refused, Snapshot, Why};
use serde::Serialize;

/// A connection of a screen, as numbered by the shell. Never used twice.
pub type Screen = u64;

/// The phone gives up waiting for an answer after this long.
pub const PATIENCE: Millis = Millis::secs(5);
/// The same for sending a text, as the network may be slow.
pub const PATIENCE_TO_SEND: Millis = Millis::secs(30);
/// How long until something that went wrong is tried again.
pub const PAUSE: Millis = Millis::secs(5);
/// More problems than this are never shown. The oldest go.
const MAX_PROBLEMS: usize = 20;

/// What the phone finds in its data folder when it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Whom it knows.
    pub contacts: Vec<Contact>,
    /// The texts. What the phone can't have written is left out: too long, or sent to a name.
    pub texts: Vec<Text>,
    /// The highest number that any text ever had, also one that can't be read.
    pub last_text: u64,
}

/// Something that happened outside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The device layer is connected.
    DevicesCame,
    /// The connection to the device layer is gone.
    DevicesLeft,
    /// It answered.
    Answered {
        /// The number of the request, from [`Effect::Ask`].
        id: u64,
        /// What.
        body: Answered,
    },
    /// It reported something.
    Reported {
        /// What.
        body: Reported,
    },
    /// A screen has connected.
    ScreenCame {
        /// On this connection.
        screen: Screen,
    },
    /// Its connection is gone.
    ScreenLeft {
        /// Which connection.
        screen: Screen,
    },
    /// A screen asks something.
    Asked {
        /// Which one.
        screen: Screen,
        /// The number of its request.
        id: u64,
        /// What.
        ask: Ask,
    },
    /// What became of an [`Effect::Store`].
    Stored {
        /// Its number.
        id: u64,
        /// Whether it is safe now.
        ok: bool,
    },
    /// [`Phone::wants_nudge`] has been true for about a second of the laptop's clock.
    Nudge,
}

/// Something to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Ask the device layer.
    Ask {
        /// The number its answer needs.
        id: u64,
        /// What.
        request: Request,
    },
    /// Answer a screen.
    Reply {
        /// Which one.
        screen: Screen,
        /// The number of its request.
        id: u64,
        /// The answer.
        body: Result<(), Refused>,
    },
    /// Show this on a screen.
    Show {
        /// On which one.
        screen: Screen,
        /// What.
        snapshot: Snapshot,
    },
    /// Keep this text, in place of the one with the same number. Then say [`Event::Stored`].
    Store {
        /// The number for the answer.
        id: u64,
        /// What to keep.
        text: Text,
    },
    /// Only for the log: what came in did nothing.
    Ignored {
        /// Why.
        why: &'static str,
    },
}

/// The whole phone.
#[derive(Clone, Debug)]
pub struct Phone {
    on: bool,
    /// The time of the device layer, as last heard.
    now: Millis,
    line: devices::Line,
    battery: Option<Battery>,
    network: Option<Network>,
    /// The time of day, and when it was that.
    clock: Option<(WallTime, Millis)>,
    calls: calls::Calls,
    texts: texts::Texts,
    contacts: Vec<Contact>,
    names: BTreeMap<PhoneNumber, String>,
    problems: Vec<Problem>,
    last_problem: u64,
    /// The screens, and whether each was shown something already.
    screens: BTreeMap<Screen, bool>,
    shown: Option<Snapshot>,
    /// The last number given to a request or to something to store.
    last_id: u64,
    /// What this step has to do.
    out: Vec<Effect>,
}

impl Phone {
    /// A phone that was just started. It is on.
    pub fn new(kept: Kept) -> Self {
        let (contacts, names) = show::contacts(kept.contacts);
        Self {
            on: true,
            now: Millis(0),
            line: devices::Line::default(),
            battery: None,
            network: None,
            clock: None,
            calls: calls::Calls::default(),
            texts: texts::Texts::new(kept.texts, kept.last_text),
            contacts,
            names,
            problems: Vec::new(),
            last_problem: 0,
            screens: BTreeMap::new(),
            shown: None,
            last_id: 0,
            out: Vec::new(),
        }
    }

    /// The time of the device layer, as last heard. For the log.
    pub fn now(&self) -> Millis {
        self.now
    }

    /// One thing happens, and everything that follows from it.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::DevicesCame => self.devices_came(),
            Event::DevicesLeft => self.devices_left(),
            Event::Answered { id, body } => {
                self.now = self.now.max(body.at);
                self.answered(id, body.result);
            }
            Event::Reported { body } => {
                self.now = self.now.max(body.at);
                self.reported(body.report);
            }
            Event::ScreenCame { screen } => _ = self.screens.insert(screen, false),
            Event::ScreenLeft { screen } => _ = self.screens.remove(&screen),
            Event::Asked { screen, id, ask } => {
                // A text is confirmed only when it is stored, so its answer comes later.
                if let Some(body) = self.asked(screen, id, ask).transpose() {
                    self.out.push(Effect::Reply { screen, id, body });
                }
            }
            Event::Stored { id, ok } => self.stored(id, ok),
            Event::Nudge => self.nudge(),
        }
        self.run_due();
        self.set_alarm();
        self.show();
        core::mem::take(&mut self.out)
    }

    /// `None` if the answer comes later.
    fn asked(&mut self, screen: Screen, id: u64, ask: Ask) -> Result<Option<()>, Refused> {
        if !self.on && ask != Ask::TurnOn {
            return Err(Refused::Off);
        }
        match ask {
            Ask::Dial { number } => self.dial(number)?,
            Ask::Answer { call } => self.act(Action::Answer, call)?,
            Ask::HangUp { call } => self.act(Action::HangUp, call)?,
            Ask::Hold { call } => self.act(Action::Hold, call)?,
            Ask::Resume { call } => self.act(Action::Resume, call)?,
            Ask::Tone { call, tone } => self.tone(call, tone)?,
            Ask::SendText { to, body } => {
                self.send_text(to, body, (screen, id))?;
                return Ok(None);
            }
            Ask::SendAgain { message } => {
                self.send_again(message, (screen, id))?;
                return Ok(None);
            }
            Ask::MarkRead { with } => {
                if !self.mark_read(&with, (screen, id))? {
                    return Ok(None);
                }
            }
            Ask::DismissEnded { call } => self.calls.dismiss(call)?,
            Ask::DismissProblem { problem } => {
                let place = self.problems.iter().position(|p| p.id == problem);
                self.problems.remove(place.ok_or(Refused::Unknown)?);
            }
            Ask::TurnOff => self.turn_off(),
            Ask::TurnOn => self.turn_on()?,
        }
        Ok(Some(()))
    }

    /// Off means: the screen is black, every call ends, no new one is let in, and texts stay with the device.
    fn turn_off(&mut self) {
        self.on = false;
        self.calls.forget_ended();
        self.problems.clear();
        self.hang_up_all();
    }

    fn turn_on(&mut self) -> Result<(), Refused> {
        if self.on {
            return Err(Refused::NotNow);
        }
        if self.is_empty() {
            return Err(Refused::Off);
        }
        self.on = true;
        // As after a start. This also brings the texts that came in the meantime.
        for device in Device::ALL {
            self.check(device);
        }
        Ok(())
    }

    fn is_empty(&self) -> bool {
        self.battery
            .is_some_and(|battery| battery.level.get() == 0 && !battery.charging)
    }

    fn battery_is(&mut self, battery: Battery) {
        self.battery = Some(battery);
        if self.on && self.is_empty() {
            self.turn_off();
        }
    }

    fn new_id(&mut self) -> u64 {
        self.last_id = self.last_id.saturating_add(1);
        self.last_id
    }

    fn ignore(&mut self, why: &'static str) {
        self.out.push(Effect::Ignored { why });
    }

    fn problem(&mut self, action: Action, why: Why) {
        // What is tried again and again would fill the screen with the same.
        let known = |p: &Problem| p.action == action && p.why == why;
        if !self.on || self.problems.iter().any(known) {
            return;
        }
        if self.problems.len() >= MAX_PROBLEMS {
            self.problems.remove(0);
        }
        self.last_problem = self.last_problem.saturating_add(1);
        self.problems.push(Problem {
            id: ProblemId(self.last_problem),
            action,
            why,
        });
    }
}
