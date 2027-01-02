//! The program: sockets, the data folder, and the log. It decides nothing.
//!
//! `phone --instance <folder>`
mod data;

use crate::{Effect, Event, Phone, Screen};
use data::Data;
use device_api::DeviceProtocol;
use phone_api::PhoneProtocol;
use serde::Serialize;
use std::borrow::ToOwned;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::process::ExitCode;
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::{eprintln, format, io};
use wire::shell::{Event as HubEvent, Hub, Instance, LinkId, Log, NotSent, Port, What};
use wire::{Message, MessageOf};

/// See [`Event::Nudge`].
const NUDGE: Duration = Duration::from_secs(1);
/// So many requests without an answer are remembered. More come together only if a device never answers, and then the phone
/// has given up the oldest long ago.
const MOST_ASKED: usize = 10_000;

/// Reads the command line, and runs until it is killed.
pub fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let instance = match (words.next().as_deref(), words.next(), words.next()) {
        (Some("--instance"), Some(folder), None) => PathBuf::from(folder),
        _ => {
            eprintln!("phone --instance <folder>");
            return ExitCode::from(2);
        }
    };
    match run(instance) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("phone: {why}");
            ExitCode::FAILURE
        }
    }
}

enum Any {
    Device(MessageOf<DeviceProtocol>),
    Screen(MessageOf<PhoneProtocol>),
}

struct Shell {
    phone: Phone,
    hub: Hub<Any>,
    devices: Port<DeviceProtocol>,
    screens: Port<PhoneProtocol>,
    /// The connection to the device layer, if there is one.
    device: Option<LinkId>,
    /// The hub has its own numbers for requests. This leads from them to those of the core.
    asked: BTreeMap<u64, u64>,
    data: Data,
    log: Log,
}

fn run(instance: PathBuf) -> io::Result<()> {
    let instance = Instance::open(instance)?;
    let named =
        |what: &'static str| move |e: io::Error| io::Error::new(e.kind(), format!("{what}: {e}"));
    let mut hub = Hub::new("phone");
    // First, as it fails if a phone is running here already. Two must not write the same data.
    let screens = hub
        .listen(&instance.socket("phone"), Any::Screen)
        .map_err(named("phone.sock"))?;
    let log = Log::open(&instance, "phone")?;
    let (data, kept, unreadable) = Data::open(&instance.data()).map_err(named("data"))?;
    let devices = hub
        .connect("device", &instance.socket("device"), Any::Device)
        .map_err(named("device.sock"))?;
    let started = (kept.contacts.len(), kept.texts.len());
    let mut shell = Shell {
        phone: Phone::new(kept),
        hub,
        devices,
        screens,
        device: None,
        asked: BTreeMap::new(),
        data,
        log,
    };
    shell.note("start", &started);
    for why in unreadable {
        eprintln!("phone: {why}");
        shell.note("unreadable_data", &why);
    }
    // A moment, and not a wait after each event: somebody who asks something all the time would put that off for ever.
    let mut nudge: Option<Instant> = None;
    loop {
        nudge = match nudge {
            _ if !shell.phone.wants_nudge() => None,
            None => Some(Instant::now() + NUDGE),
            Some(at) if at <= Instant::now() => {
                shell.step(Event::Nudge);
                nudge = None;
                continue;
            }
            known => known,
        };
        let wait = nudge.map(|at| at.saturating_duration_since(Instant::now()));
        if let Some(event) = shell.hub.next(wait) {
            shell.take(event);
        }
    }
}

impl Shell {
    fn take(&mut self, event: HubEvent<Any>) {
        let link = event.link;
        let screen: Screen = link.0;
        let is_screen = self.screens.is(&event);
        let event = match event.what {
            What::Opened { with, .. } => {
                self.note("connected", &(with, link.0));
                if is_screen {
                    Event::ScreenCame { screen }
                } else {
                    self.device = Some(link);
                    self.asked.clear();
                    Event::DevicesCame
                }
            }
            What::Closed if is_screen => Event::ScreenLeft { screen },
            What::Closed => {
                self.device = None;
                Event::DevicesLeft
            }
            What::Message(Any::Screen(Message::Request { id, body: ask })) => {
                Event::Asked { screen, id, ask }
            }
            What::Message(Any::Device(Message::Answer { id, body })) => {
                match self.asked.remove(&id) {
                    Some(id) => Event::Answered { id, body },
                    None => return self.note("unexpected", &"an answer to nothing"),
                }
            }
            What::Message(Any::Device(Message::Report { body })) => Event::Reported { body },
            What::Message(_) => return self.note("unexpected", &"not a message for here"),
            What::Unreadable(why) => return self.note("unreadable", &why),
            What::Refused { id, error } => return self.note("refused", &(id, error)),
        };
        self.step(event);
    }

    fn step(&mut self, event: Event) {
        let mut events = VecDeque::from([event]);
        while let Some(event) = events.pop_front() {
            self.note("event", &event);
            for effect in self.phone.step(event) {
                // What screens are shown follows from the rest, and is long.
                if !matches!(effect, Effect::Show { .. }) {
                    self.note("effect", &effect);
                }
                if let Some(event) = self.carry_out(effect) {
                    events.push_back(event);
                }
            }
        }
    }

    fn carry_out(&mut self, effect: Effect) -> Option<Event> {
        let sent = match effect {
            Effect::Ask { id, request } => match self.device {
                None => Err(NotSent::Gone),
                Some(link) => self.hub.request(self.devices, link, request).map(|number| {
                    self.asked.insert(number, id);
                    if self.asked.len() > MOST_ASKED {
                        self.asked.pop_first();
                    }
                }),
            },
            Effect::Reply { screen, id, body } => {
                self.hub.answer(self.screens, LinkId(screen), id, body)
            }
            Effect::Show { screen, snapshot } => {
                self.hub.report(self.screens, LinkId(screen), snapshot)
            }
            Effect::Store { id, text } => {
                let stored = self.data.store(&text);
                if let Err(why) = &stored {
                    eprintln!("phone: can't store a text: {why}");
                    self.note("not_stored", &why.to_string());
                }
                let ok = stored.is_ok();
                return Some(Event::Stored { id, ok });
            }
            Effect::Ignored { .. } => Ok(()),
        };
        if let Err(why) = sent {
            let why = match why {
                NotSent::Gone => "the connection is gone".to_owned(),
                NotSent::TooSlow => "the other end doesn't read".to_owned(),
                NotSent::Unwritable(why) => why.to_string(),
            };
            self.note("not_sent", &why);
        }
        None
    }

    fn note(&mut self, event: &str, detail: &impl Serialize) {
        if let Err(why) = self.log.write(Some(self.phone.now().0), event, detail) {
            let why: String = why.to_string();
            eprintln!("phone: can't write the log: {why}");
        }
    }
}
