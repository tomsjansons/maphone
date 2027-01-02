//! Everything that can be said, and its text.
use crate::expect::Expect;
use crate::find::ROLES;
use crate::times::{Clock, Span};
use crate::words::{Plain, Quoted};
use alloc::string::String;
use core::fmt;
use device_api::{Millis, Network, NetworkKind, RequestKind};
use sim_api::{Coverage, FaultKind, FaultOn, Key, OtherSide, Target, Who, WorldCommand};

/// One thing to do or to look at. Its text can be read again, and gives the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Something happens in the made-up world.
    ///
    /// Three of these have no words, and no text gives them: [`WorldCommand::TimeTo`], [`WorldCommand::TimeSkip`] and
    /// [`WorldCommand::Watch`]. They belong to those who play and record, and to the controls. Their text is a comment.
    World(WorldCommand),
    /// Something with a screen.
    Screen(Window, Act),
    /// Something with one of the programs themselves.
    Program(Deed, Program),
    /// Shows what has happened so far.
    Log,
}

/// What to do with a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Ends it at once, without letting it tidy up.
    Kill,
    /// Starts it again. If it still runs, it is killed first.
    Restart,
}

/// One of the programs of an instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Program {
    /// The made-up world. Begins anew when it is started again.
    World,
    /// The phone service.
    Phone,
    /// What draws the phone's screen.
    Screen,
    /// The controls of the world.
    Controls,
}

impl Program {
    /// All there are.
    pub const ALL: [Self; 4] = [Self::World, Self::Phone, Self::Screen, Self::Controls];

    /// Its word in a command.
    pub fn word(self) -> &'static str {
        word_for(&PROGRAMS, &self)
    }
}

/// Which screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// That of the phone.
    Phone,
    /// The controls.
    Controls,
}

/// What to do with a screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Shows what is on it.
    Tree {
        /// With the looks.
        style: bool,
        /// As JSON. Text has no looks, so with `style` it is always JSON.
        json: bool,
    },
    /// Writes a picture.
    Screenshot {
        /// Where to.
        file: String,
    },
    /// Taps. With a label, the screen finds the one that can be tapped.
    Tap(Target),
    /// Types.
    Type {
        /// What.
        text: String,
    },
    /// Presses a key, or the power button.
    Press(Key),
    /// Fails if it isn't so.
    Expect(Expect),
    /// Lets time pass until it is so.
    Wait {
        /// What for.
        what: Expect,
        /// How long at most. [`DEFAULT_WAIT`] if nothing is said.
        within: Millis,
    },
}

/// How long `wait` waits if it isn't told.
pub const DEFAULT_WAIT: Millis = Millis::secs(60);

/// A command of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The number of its line, from 1. `None` if it isn't from a file.
    pub number: Option<usize>,
    /// What it says.
    pub command: Command,
}

impl From<Command> for Line {
    fn from(command: Command) -> Self {
        Self {
            number: None,
            command,
        }
    }
}

/// How requests are called. Each in the words of `device-api`.
pub(crate) const REQUESTS: [(&str, RequestKind); 14] = [
    ("calls-state", RequestKind::CallsState),
    ("call-start", RequestKind::CallStart),
    ("call-answer", RequestKind::CallAnswer),
    ("call-hang-up", RequestKind::CallHangUp),
    ("call-hold", RequestKind::CallHold),
    ("call-resume", RequestKind::CallResume),
    ("call-tone", RequestKind::CallTone),
    ("texts-state", RequestKind::TextsState),
    ("text-send", RequestKind::TextSend),
    ("text-taken", RequestKind::TextTaken),
    ("battery-state", RequestKind::BatteryState),
    ("network-state", RequestKind::NetworkState),
    ("time-state", RequestKind::TimeState),
    ("wake-at", RequestKind::WakeAt),
];

pub(crate) const PROGRAMS: [(&str, Program); 4] = [
    ("world", Program::World),
    ("phone", Program::Phone),
    ("screen", Program::Screen),
    ("controls", Program::Controls),
];

/// How keys are called. In one word each, as a command has no quotes for them.
pub(crate) const KEYS: [(&str, Key); 6] = [
    ("power", Key::Power),
    ("enter", Key::Enter),
    ("backspace", Key::Backspace),
    ("tab", Key::Tab),
    ("back-tab", Key::BackTab),
    ("escape", Key::Escape),
];

pub(crate) const FAULTS: [(&str, FaultKind); 3] = [
    ("fails", FaultKind::Fails),
    ("ignored", FaultKind::Ignored),
    ("answer-lost", FaultKind::AnswerLost),
];

pub(crate) const KINDS: [(&str, NetworkKind); 4] = [
    ("2g", NetworkKind::G2),
    ("3g", NetworkKind::G3),
    ("4g", NetworkKind::G4),
    ("5g", NetworkKind::G5),
];

/// The word for a value.
pub(crate) fn word_for<T: PartialEq>(table: &[(&'static str, T)], value: &T) -> &'static str {
    let found = table.iter().find(|(_, one)| one == value);
    found.map_or("", |(word, _)| word)
}

/// What a kind of request is called in `fault`.
pub fn request_word(kind: RequestKind) -> &'static str {
    word_for(&REQUESTS, &kind)
}

pub(crate) fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World(command) => world(f, command),
            Self::Screen(window, act) => {
                if *window == Window::Controls {
                    f.write_str("controls ")?;
                }
                write!(f, "{act}")
            }
            Self::Program(Deed::Kill, program) => write!(f, "kill {}", program.word()),
            Self::Program(Deed::Restart, program) => write!(f, "restart {}", program.word()),
            Self::Log => f.write_str("log"),
        }
    }
}

struct Person<'a>(&'a Who);

impl fmt::Display for Person<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Who::Name(name) => write!(f, "{}", Plain(name)),
            Who::Number(number) => write!(f, "{}", Plain(number.as_str())),
            Who::Hidden => f.write_str("hidden"),
        }
    }
}

fn world(f: &mut fmt::Formatter<'_>, command: &WorldCommand) -> fmt::Result {
    match command {
        WorldCommand::CallFrom { who } => write!(f, "call from {}", Person(who)),
        WorldCommand::TextFrom { who, body } => {
            write!(f, "text from {} {}", Person(who), Quoted(body))
        }
        WorldCommand::OtherSide { who, does } => {
            f.write_str("other side ")?;
            if let Some(who) = who {
                write!(f, "of {} ", Person(who))?;
            }
            f.write_str(match does {
                OtherSide::Answers => "answers",
                OtherSide::HangsUp => "hangs up",
                OtherSide::LosesLine => "loses line",
            })
        }
        WorldCommand::Battery { level } => write!(f, "battery {}", level.get()),
        WorldCommand::Charging { on } => write!(f, "charging {}", on_off(*on)),
        WorldCommand::Network(coverage) => match coverage {
            Coverage::None | Coverage::Exactly(Network::None) => f.write_str("network none"),
            Coverage::Slow => f.write_str("network slow"),
            Coverage::Good => f.write_str("network good"),
            Coverage::Exactly(Network::On { kind, strength }) => {
                write!(f, "network {} {}", word_for(&KINDS, kind), strength.get())
            }
        },
        WorldCommand::TimeBy { by } => write!(f, "time +{}", Span(*by)),
        WorldCommand::SetClock(to) => write!(f, "time {}", Clock(to)),
        WorldCommand::Device { device, here } => write!(f, "device {device} {}", on_off(*here)),
        WorldCommand::Fault(fault) => {
            let on = match &fault.on {
                FaultOn::Device(device) => device.name(),
                FaultOn::Request(kind) => request_word(*kind),
            };
            write!(f, "fault {on} {}", word_for(&FAULTS, &fault.kind))?;
            fault
                .times
                .map_or(Ok(()), |times| write!(f, " {times} times"))
        }
        WorldCommand::NoFaults => f.write_str("no faults"),
        WorldCommand::Situation => f.write_str("situation"),
        WorldCommand::TimeTo { at } => write!(f, "# time to {} after the start", Span(*at)),
        WorldCommand::TimeSkip { by } => write!(f, "# time skips {}", Span(*by)),
        WorldCommand::Watch => f.write_str("# watch"),
    }
}

impl fmt::Display for Act {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree { style, json } => {
                f.write_str("tree")?;
                f.write_str(if *json { " --json" } else { "" })?;
                f.write_str(if *style { " --style" } else { "" })
            }
            Self::Screenshot { file } => write!(f, "screenshot {}", Plain(file)),
            Self::Tap(Target::Label(label)) => write!(f, "tap {}", Quoted(label)),
            Self::Tap(Target::WithRole { role, label }) => {
                write!(f, "tap {} {}", word_for(&ROLES, role), Quoted(label))
            }
            Self::Tap(Target::At { x, y }) => write!(f, "tap {x},{y}"),
            Self::Type { text } => write!(f, "type {}", Quoted(text)),
            Self::Press(key) => write!(f, "press {}", word_for(&KEYS, key)),
            Self::Expect(what) => write!(f, "expect {what}"),
            Self::Wait { what, within } => {
                write!(f, "wait {what}")?;
                if *within == DEFAULT_WAIT {
                    Ok(())
                } else {
                    write!(f, " within {}", Span(*within))
                }
            }
        }
    }
}
