//! The made-up world: people, battery, network and time. See README.md.
//!
//! ```text
//! World::new(start) ─> step(event) ─> effects
//! ```
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod calls;
mod commands;
mod faults;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod people;
#[cfg(feature = "std")]
pub mod shell;
mod texts;

#[cfg(feature = "fuzz")]
pub use fuzzing::{choose_command, fuzz};
pub use people::people;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use device_api::{
    Answer, Answered, Battery, BatteryRequest, Device, Error, Millis, Network, NetworkKind,
    NetworkRequest, Percent, Report, Reported, Request, TimeRequest, TimeState, WallTime,
};
use faults::Faults;
use serde::Serialize;
use sim_api::{
    ClockMode, FaultKind, Situation, WorldCommand, WorldDone, WorldProblem, WorldReport,
};

/// A connection, as numbered by the shell. Never used twice.
pub type Link = u64;

/// What the world begins with. Whatever isn't the same each time comes in here.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Start {
    /// Who moves the time.
    pub mode: ClockMode,
    /// The time of day at the beginning.
    pub clock: WallTime,
    /// Another number each time, see [`device_api::TextsState::started`].
    pub started: u64,
}

/// Something that happened outside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The laptop's clock: so long since the start, with the time that the laptop slept. Ignored in [`ClockMode::Manual`].
    ///
    /// All of it passes at once, as with [`WorldCommand::TimeSkip`]: everything due until then happens at its own moment.
    Tick {
        /// How long.
        at: Millis,
    },
    /// A phone has connected.
    PhoneCame {
        /// On this connection.
        link: Link,
    },
    /// Its connection is gone.
    PhoneLeft {
        /// Which connection.
        link: Link,
    },
    /// A phone asks something.
    Asked {
        /// Which phone.
        link: Link,
        /// The number of the request.
        id: u64,
        /// What.
        request: Request,
    },
    /// `sim` or the controls want something.
    Command {
        /// Who.
        link: Link,
        /// The number of the request.
        id: u64,
        /// What.
        command: WorldCommand,
    },
    /// The connection of `sim` or the controls is gone.
    ControlLeft {
        /// Which connection.
        link: Link,
    },
}

/// Something to send.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// An answer to a phone.
    Answer {
        /// To which one.
        link: Link,
        /// The number of its request.
        id: u64,
        /// The answer.
        body: Answered,
    },
    /// A report to a phone.
    Report {
        /// To which one.
        link: Link,
        /// The report.
        body: Reported,
    },
    /// The reply to a command.
    Reply {
        /// To whom.
        link: Link,
        /// The number of the command.
        id: u64,
        /// The reply.
        body: Result<WorldDone, WorldProblem>,
    },
    /// A report to a watcher.
    Show {
        /// To whom.
        link: Link,
        /// What was done, or how everything is now.
        body: WorldReport,
    },
    /// Only for the log: what came in did nothing.
    Ignored {
        /// Why.
        why: &'static str,
    },
}

/// With the laptop's clock, so soon after it woke up everything that was due while it slept has happened.
const LONGEST_WAIT: Millis = Millis::secs(1);

/// The whole world.
#[derive(Clone, Debug)]
pub struct World {
    mode: ClockMode,
    started: u64,
    at: Millis,
    /// How much further that is than the laptop's clock, as somebody was in a hurry.
    skipped: Millis,
    /// The time of day when `at` was `set_at`.
    clock: WallTime,
    set_at: Millis,
    battery: Battery,
    network: Network,
    missing: BTreeSet<Device>,
    calls: calls::Calls,
    texts: texts::Texts,
    faults: Faults,
    /// The phones that are connected, and when each wants to be woken.
    phones: BTreeMap<Link, Option<Millis>>,
    watchers: BTreeSet<Link>,
    /// What this step has to send.
    out: Vec<Effect>,
}

impl World {
    /// A new one: battery 80 %, good network, all devices there, nobody calls.
    pub fn new(start: Start) -> Self {
        Self {
            mode: start.mode,
            started: start.started,
            at: Millis(0),
            skipped: Millis(0),
            clock: start.clock,
            set_at: Millis(0),
            battery: Battery {
                level: Percent::new(80).unwrap_or(Percent::FULL),
                charging: false,
            },
            network: GOOD,
            missing: BTreeSet::new(),
            calls: calls::Calls::default(),
            texts: texts::Texts::default(),
            faults: Faults::default(),
            phones: BTreeMap::new(),
            watchers: BTreeSet::new(),
            out: Vec::new(),
        }
    }

    /// Time since the start.
    pub fn at(&self) -> Millis {
        self.at
    }

    /// When the shell should send the next [`Event::Tick`] at the latest, by the same clock. `None` with [`ClockMode::Manual`].
    ///
    /// Never long after the last one: who waits doesn't notice that the laptop slept, and would wait for the rest of its time afterwards.
    pub fn next_tick(&self) -> Option<Millis> {
        let soon = self.at.since(self.skipped).plus(LONGEST_WAIT);
        let next = self.next_due().map_or(soon, |due| due.min(soon));
        (self.mode == ClockMode::Real).then_some(next)
    }

    /// When the next thing happens by itself, by the same clock as [`Event::Tick`].
    pub fn next_due(&self) -> Option<Millis> {
        self.due().map(|due| due.since(self.skipped))
    }

    fn due(&self) -> Option<Millis> {
        let wakes = self.phones.values().flatten().copied();
        wakes
            .chain(self.calls.next_due())
            .chain(self.texts.next_due())
            .min()
    }

    /// One thing happens, and everything that follows from it at the same moment.
    pub fn step(&mut self, event: Event) -> Vec<Effect> {
        let before = (!self.watchers.is_empty()).then(|| self.situation());
        match event {
            Event::Tick { at } => self.tick(at),
            Event::PhoneCame { link } => {
                self.phones.insert(link, None);
            }
            Event::PhoneLeft { link } => {
                self.phones.remove(&link);
            }
            Event::Asked { link, id, request } => {
                if self.phones.contains_key(&link) {
                    self.asked(link, id, request);
                } else {
                    self.ignore("this phone isn't connected");
                }
            }
            Event::Command { link, id, command } => {
                let (at, watchers) = (self.at, self.watchers.clone());
                let body = self.command(link, command.clone());
                let done = body.clone();
                self.out.push(Effect::Reply { link, id, body });
                if let Ok(done) = done
                    && command.changes_something()
                {
                    let body = WorldReport::Did { at, command, done };
                    self.show(&watchers, &body);
                }
            }
            Event::ControlLeft { link } => {
                self.watchers.remove(&link);
            }
        }
        if let Some(before) = before {
            let now = self.situation();
            if self.is_news(&before, &now) {
                let watchers = self.watchers.clone();
                self.show(&watchers, &WorldReport::Situation(now));
            }
        }
        core::mem::take(&mut self.out)
    }

    /// Whether the watchers are told. With the laptop's clock, time alone is news only when the clock shows another minute.
    fn is_news(&self, before: &Situation, now: &Situation) -> bool {
        let minute = |one: &Situation| one.clock.utc_ms().div_euclid(60_000);
        if self.mode == ClockMode::Manual || minute(before) != minute(now) {
            return now != before;
        }
        let same_time = Situation {
            at: before.at,
            clock: before.clock,
            ..now.clone()
        };
        same_time != *before
    }

    fn show(&mut self, watchers: &BTreeSet<Link>, body: &WorldReport) {
        self.out.extend(watchers.iter().map(|link| Effect::Show {
            link: *link,
            body: body.clone(),
        }));
    }

    fn ignore(&mut self, why: &'static str) {
        self.out.push(Effect::Ignored { why });
    }

    fn here(&self, device: Device) -> bool {
        !self.missing.contains(&device)
    }

    fn clock(&self) -> WallTime {
        self.clock.plus(self.at.since(self.set_at))
    }

    /// Tells all phones, if the device is there.
    fn report(&mut self, report: Report) {
        let missing = report.device().is_some_and(|device| !self.here(device));
        if missing && !matches!(report, Report::Gone(_)) {
            return;
        }
        let at = self.at;
        for link in self.phones.keys() {
            self.out.push(Effect::Report {
                link: *link,
                body: Reported {
                    at,
                    report: report.clone(),
                },
            });
        }
    }

    /// The laptop's time.
    fn tick(&mut self, at: Millis) {
        if self.mode == ClockMode::Manual {
            self.ignore("the time is moved by hand");
            return;
        }
        self.pass(at.plus(self.skipped).min(commands::END));
    }

    /// Everything due until then happens, each at its own moment.
    fn pass(&mut self, at: Millis) {
        while let Some(due) = self.due().filter(|due| *due <= at) {
            self.at = self.at.max(due);
            self.run_due();
        }
        self.at = self.at.max(at);
    }

    /// Goes to the next thing that is due, at most to `target`.
    fn go_on(&mut self, target: Millis) {
        self.at = self
            .due()
            .map_or(target, |due| due.min(target))
            .max(self.at);
        self.run_due();
    }

    /// Everything that is due now happens.
    fn run_due(&mut self) {
        self.run_calls();
        self.run_texts();
        let at = self.at;
        for (link, wake) in &mut self.phones {
            if wake.is_some_and(|wake| wake <= at) {
                *wake = None;
                self.out.push(Effect::Report {
                    link: *link,
                    body: Reported {
                        at,
                        report: Report::WakeUp,
                    },
                });
            }
        }
    }

    fn asked(&mut self, link: Link, id: u64, request: Request) {
        // The alarm belongs to no device, so it is always there.
        let here = request.device().is_none_or(|device| self.here(device));
        let fault = if here {
            self.faults.meets(&request)
        } else {
            None
        };
        // What the request causes is reported after its answer.
        let place = self.out.len();
        let result = match fault {
            _ if !here => Err(Error::Missing),
            Some(FaultKind::Fails) => Err(Error::Failed),
            Some(FaultKind::Ignored) => {
                self.ignore("a fault: the request is ignored");
                return;
            }
            Some(FaultKind::AnswerLost) | None => self.obey(link, request),
        };
        if fault == Some(FaultKind::AnswerLost) {
            self.out.insert(
                place,
                Effect::Ignored {
                    why: "a fault: the answer is lost",
                },
            );
        } else {
            self.out.insert(
                place,
                Effect::Answer {
                    link,
                    id,
                    body: Answered {
                        at: self.at,
                        result,
                    },
                },
            );
        }
    }

    /// Does what a phone asks. The device is there.
    fn obey(&mut self, link: Link, request: Request) -> Result<Answer, Error> {
        match request {
            Request::Calls(request) => self.ask_calls(request),
            Request::Texts(request) => self.ask_texts(request),
            Request::Battery(BatteryRequest::State) => Ok(Answer::Battery(self.battery)),
            Request::Network(NetworkRequest::State) => Ok(Answer::Network(self.network)),
            Request::Time(TimeRequest::State) => Ok(Answer::Time(TimeState {
                clock: self.clock(),
            })),
            Request::WakeAt { at } => {
                self.phones.insert(link, at);
                // If the moment has passed, it rings at once.
                self.run_due();
                Ok(Answer::Done)
            }
        }
    }
}

const GOOD: Network = on(NetworkKind::G4, 90);
const SLOW: Network = on(NetworkKind::G2, 25);

const fn on(kind: NetworkKind, strength: u8) -> Network {
    match Percent::new(strength) {
        Some(strength) => Network::On { kind, strength },
        None => Network::None,
    }
}
