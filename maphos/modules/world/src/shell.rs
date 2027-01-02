//! The program: sockets, the laptop's clock, and the log. It decides nothing.
//!
//! `world --instance <folder> [--clock manual|real] [--utc-offset <minutes>]`, or `world --contacts`.
use crate::{Effect, Event, Start, World};
use device_api::{DeviceProtocol, Millis, WallTime};
use rustix::time::{ClockId, clock_gettime};
use serde::Serialize;
use sim_api::{ClockMode, WorldProtocol};
use std::borrow::ToOwned;
use std::path::PathBuf;
use std::process::ExitCode;
use std::string::{String, ToString};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{eprintln, format, io};
use wire::shell::{Event as HubEvent, Hub, Instance, LinkId, Log, NotSent, Port, What};
use wire::{Message, MessageOf};

const USAGE: &str = "world --instance <folder> [--clock manual|real] [--utc-offset <minutes>]
world --contacts    prints the made-up people as contacts for the phone";

/// With the clock moved by hand every world begins on Monday, 4 January 2027, at 9:00 in Latvia.
const MANUAL_START: i64 = 1_799_046_000_000;
const MANUAL_OFFSET: i16 = 120;

enum Arguments {
    Contacts,
    Run {
        instance: PathBuf,
        mode: ClockMode,
        utc_offset: Option<i16>,
    },
}

fn arguments(mut words: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let (mut instance, mut mode, mut utc_offset) = (None, ClockMode::Manual, None);
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} needs a value"));
        match word.as_str() {
            "--contacts" => return Ok(Arguments::Contacts),
            "--instance" => instance = Some(PathBuf::from(value()?)),
            "--clock" => {
                mode = match value()?.as_str() {
                    "manual" => ClockMode::Manual,
                    "real" => ClockMode::Real,
                    other => return Err(format!("no such clock: {other}")),
                }
            }
            "--utc-offset" => {
                utc_offset = Some(value()?.parse().map_err(|e| format!("--utc-offset: {e}"))?)
            }
            other => return Err(format!("unknown: {other}")),
        }
    }
    let instance = instance.ok_or("--instance is missing")?;
    Ok(Arguments::Run {
        instance,
        mode,
        utc_offset,
    })
}

/// Reads the command line, and runs until it is killed.
pub fn main() -> ExitCode {
    let (instance, mode, utc_offset) = match arguments(std::env::args().skip(1)) {
        Ok(Arguments::Run {
            instance,
            mode,
            utc_offset,
        }) => (instance, mode, utc_offset),
        Ok(Arguments::Contacts) => {
            return match serde_json::to_writer_pretty(io::stdout(), &crate::people()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let clock = match mode {
        ClockMode::Manual => WallTime::new(MANUAL_START, utc_offset.unwrap_or(MANUAL_OFFSET)),
        ClockMode::Real => WallTime::new(now_ms, utc_offset.unwrap_or(0)),
    };
    let clock = match clock {
        Ok(clock) => clock,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let start = Start {
        mode,
        clock,
        started: now_ms.unsigned_abs(),
    };
    match run(instance, start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("world: {why}");
            ExitCode::FAILURE
        }
    }
}

enum Any {
    Phone(MessageOf<DeviceProtocol>),
    Control(MessageOf<WorldProtocol>),
}

struct Shell {
    world: World,
    hub: Hub<Any>,
    phones: Port<DeviceProtocol>,
    controls: Port<WorldProtocol>,
    log: Log,
}

fn run(instance: PathBuf, start: Start) -> io::Result<()> {
    let instance = Instance::open(instance)?;
    let named =
        |what: &'static str| move |e: io::Error| io::Error::new(e.kind(), format!("{what}: {e}"));
    let mut hub = Hub::new("world");
    let phones = hub
        .listen(&instance.socket("device"), Any::Phone)
        .map_err(named("device.sock"))?;
    let controls = hub
        .listen(&instance.socket("world"), Any::Control)
        .map_err(named("world.sock"))?;
    let log = Log::open(&instance, "world")?;
    let mut shell = Shell {
        world: World::new(start),
        hub,
        phones,
        controls,
        log,
    };
    shell.note("start", &start);

    let began = since_boot();
    let passed = || since_boot().since(began);
    loop {
        let tick = shell.world.next_tick();
        let wait = tick.map(|at| Duration::from_millis(at.since(passed()).0));
        let event = shell.hub.next(wait);
        if start.mode == ClockMode::Real {
            shell.step(Event::Tick { at: passed() });
        }
        if let Some(event) = event {
            shell.take(event);
        }
    }
}

/// The laptop's clock, which goes on while it sleeps. `Instant` stands still then.
fn since_boot() -> Millis {
    let now = clock_gettime(ClockId::Boottime);
    let whole = u64::try_from(now.tv_sec).unwrap_or(0).saturating_mul(1000);
    let rest = u64::try_from(now.tv_nsec / 1_000_000).unwrap_or(0);
    Millis(whole.saturating_add(rest))
}

impl Shell {
    fn take(&mut self, event: HubEvent<Any>) {
        let link = event.link.0;
        let is_phone = self.phones.is(&event);
        let event = match event.what {
            What::Opened { with, .. } => {
                self.note("connected", &(with, link));
                if !is_phone {
                    return;
                }
                Event::PhoneCame { link }
            }
            What::Closed if is_phone => Event::PhoneLeft { link },
            What::Closed => Event::ControlLeft { link },
            What::Message(Any::Phone(Message::Request { id, body })) => Event::Asked {
                link,
                id,
                request: body,
            },
            What::Message(Any::Control(Message::Request { id, body })) => Event::Command {
                link,
                id,
                command: body,
            },
            What::Message(_) => return self.note("unexpected", &"only requests can be sent here"),
            What::Unreadable(why) => return self.note("unreadable", &why),
            What::Refused { id, error } => return self.note("refused", &(id, error)),
        };
        self.step(event);
    }

    fn step(&mut self, event: Event) {
        if !matches!(event, Event::Tick { .. }) {
            self.note("event", &event);
        }
        for effect in self.world.step(event) {
            // What the controls are shown follows from the rest, and is long.
            if !matches!(effect, Effect::Show { .. }) {
                self.note("effect", &effect);
            }
            let sent = match effect {
                Effect::Answer { link, id, body } => {
                    self.hub.answer(self.phones, LinkId(link), id, body)
                }
                Effect::Report { link, body } => self.hub.report(self.phones, LinkId(link), body),
                Effect::Reply { link, id, body } => {
                    self.hub.answer(self.controls, LinkId(link), id, body)
                }
                Effect::Show { link, body } => self.hub.report(self.controls, LinkId(link), body),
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
        }
    }

    fn note(&mut self, event: &str, detail: &impl Serialize) {
        if let Err(why) = self.log.write(Some(self.world.at().0), event, detail) {
            eprintln!("world: can't write the log: {why}");
        }
    }
}
