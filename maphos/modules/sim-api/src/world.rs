//! What can be asked of the made-up world.
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use device_api::{
    Battery, Call, CallId, CallState, DateTime, Device, Direction, EndReason, Millis, Network,
    Percent, PhoneNumber, RequestKind, SentState, TextId, WallTime,
};
use serde::{Deserialize, Serialize};

/// What the world can be told to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldCommand {
    /// Somebody calls the phone.
    CallFrom {
        /// Who.
        who: Who,
    },
    /// Somebody sends the phone a text. If the phone is out of reach, it comes later.
    TextFrom {
        /// Who.
        who: Who,
        /// What. Not empty, and at most [`device_api::MAX_TEXT`] characters.
        body: String,
    },
    /// The other end of a call does something.
    OtherSide {
        /// Whose. `None` if there is only one call.
        who: Option<Who>,
        /// What.
        does: OtherSide,
    },
    /// Sets how full the battery is. It doesn't change by itself.
    Battery {
        /// How full.
        level: Percent,
    },
    /// Connects or removes the power.
    Charging {
        /// Whether there is power.
        on: bool,
    },
    /// Sets the telephone network.
    Network(Coverage),
    /// Lets time pass, **to the next thing that is due and no further**. Only with [`ClockMode::Manual`].
    ///
    /// The reply is [`WorldDone::Time`]. If it isn't there yet, wait until all is quiet, and go on with
    /// [`WorldCommand::TimeTo`] and the `target` from the reply.
    TimeBy {
        /// How much.
        by: Millis,
    },
    /// The same, up to a moment of [`Situation::at`].
    TimeTo {
        /// Which moment. Not one that has passed.
        at: Millis,
    },
    /// Lets time pass at once, with both clocks. Everything that is due until then happens, each at its own moment, but the phone hears of
    /// all of it only afterwards, as if it had slept. For that, and for whoever can't know when all is quiet, such as the controls.
    TimeSkip {
        /// How much.
        by: Millis,
    },
    /// Sets the time of day. No time passes by that. Works in both modes.
    SetClock(SetClock),
    /// Takes a device away, or gives it back. With `calls` off it is as if the phone had no modem.
    Device {
        /// Which.
        device: Device,
        /// Whether it is there.
        here: bool,
    },
    /// Makes requests of the phone fail. Replaces an earlier fault on the same.
    Fault(Fault),
    /// Removes all faults.
    NoFaults,
    /// Tells how everything is now.
    Situation,
    /// From now on, this connection gets a [`WorldReport`] for each thing done, and when something has changed.
    /// Answered with [`WorldDone::Situation`].
    Watch,
}

impl WorldCommand {
    /// Whether it does something to the world. The others only ask.
    pub fn changes_something(&self) -> bool {
        !matches!(self, Self::Situation | Self::Watch)
    }
}

/// What a watcher is told, in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // There is one of these at a time, not a list of them.
pub enum WorldReport {
    /// A command was carried out, whoever sent it. Not told for those that did nothing, or only asked. For recording:
    /// sending all `command`s again in this order plays the same again.
    Did {
        /// When it came, in the time of [`Situation::at`].
        at: Millis,
        /// What was asked for.
        command: WorldCommand,
        /// What it did. For time, [`WorldDone::Time::target`](WorldDone::Time) tells which commands belong to the same wait.
        done: WorldDone,
    },
    /// Something has changed, by a command or by itself. This is how everything is now.
    Situation(Situation),
}

/// Somebody outside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// One of the made-up people. Large and small letters, and marks such as in `ā`, make no difference.
    Name(String),
    /// A number. May be that of one of them.
    Number(PhoneNumber),
    /// Somebody who hides the number.
    Hidden,
}

impl Who {
    /// From a word that somebody typed: `hidden`, a number, or else a name.
    pub fn from_word(word: &str) -> Self {
        if word == "hidden" {
            return Self::Hidden;
        }
        PhoneNumber::new(word).map_or_else(|_| Self::Name(word.into()), Self::Number)
    }
}

impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Number(number) => write!(f, "{number}"),
            Self::Hidden => f.write_str("a hidden number"),
        }
    }
}

/// What the other end of a call can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtherSide {
    /// Answers the phone's call.
    Answers,
    /// Hangs up. Before answering, this means refusing.
    HangsUp,
    /// Nobody does anything, but the line breaks. Only once it was answered, or is ringing here.
    LosesLine,
}

/// A telephone network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    /// Out of reach. Ends all calls.
    None,
    /// 2G and weak. Texts take longer.
    Slow,
    /// 4G and strong.
    Good,
    /// Precisely this.
    Exactly(Network),
}

/// A new time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetClock {
    /// On the same day, in the same time zone.
    TimeOfDay {
        /// From 0 to 23.
        hour: u8,
        /// From 0 to 59.
        minute: u8,
    },
    /// In the same time zone.
    Local(DateTime),
    /// Precisely this, with its time zone.
    Exactly(WallTime),
}

/// How requests of the phone go wrong. If the device is missing, it answers that, whatever the fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    /// Which requests.
    pub on: FaultOn,
    /// How.
    pub kind: FaultKind,
    /// How many times. `None` until it is removed.
    pub times: Option<u32>,
}

/// Which requests go wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultOn {
    /// All to this device. A fault on a single kind of request goes first.
    Device(Device),
    /// Those of one kind.
    Request(RequestKind),
}

/// How a request goes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    /// Nothing is done, and the answer is [`device_api::Error::Failed`].
    Fails,
    /// Nothing is done, and there is no answer.
    Ignored,
    /// It is done, but there is no answer.
    AnswerLost,
}

/// Who moves the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockMode {
    /// Commands do. Otherwise it stands still.
    Manual,
    /// The laptop's clock does.
    Real,
}

/// How everything in the world is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Situation {
    /// Time since the world started.
    pub at: Millis,
    /// Who moves it.
    pub mode: ClockMode,
    /// The time of day.
    pub clock: WallTime,
    /// The battery.
    pub battery: Battery,
    /// The telephone network.
    pub network: Network,
    /// The devices that are taken away.
    pub missing: Vec<Device>,
    /// The calls going on, in the order of their numbers.
    pub calls: Vec<Live>,
    /// How many texts are still on their way to the phone.
    pub texts_waiting: u32,
    /// The latest texts from the phone, at most [`MAX_SHOWN_TEXTS`], the oldest first.
    pub texts_sent: Vec<FromPhone>,
    /// The faults.
    pub faults: Vec<Fault>,
    /// How many phones are connected. One, if all is well.
    pub phones: u32,
    /// Everybody who can call.
    pub people: Vec<Person>,
}

/// How many texts from the phone a [`Situation`] has. It is sent after every change, so it has to stay small.
pub const MAX_SHOWN_TEXTS: usize = 20;

/// A text that the phone has sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FromPhone {
    /// Its number.
    pub id: TextId,
    /// To whom: the name, or the number if nobody has it.
    pub to: String,
    /// What it says.
    pub body: String,
    /// How far it is.
    pub state: SentState,
}

/// A call, and who it is with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Live {
    /// The name, the number, or "a hidden number".
    pub with: String,
    /// The call as the phone knows it.
    pub call: Call,
}

/// One of the made-up people. Its JSON can be read as a contact of the phone as well.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// The name.
    pub name: String,
    /// The number. Nobody real has it.
    pub number: PhoneNumber,
    /// What happens when you call, in words.
    pub when_called: String,
}

/// What a command has done. Everything caused by it at the same moment has been sent by then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldDone {
    /// The phone is being called.
    Calling {
        /// The number of the call.
        call: CallId,
        /// By whom.
        from: String,
    },
    /// The text has reached the phone.
    TextArrived {
        /// The number of the text.
        text: TextId,
        /// From whom.
        from: String,
    },
    /// The text comes when the phone can be reached, and after older ones from the same person.
    TextWaits {
        /// From whom.
        from: String,
    },
    /// The call is in this state now.
    Call {
        /// Which call.
        call: CallId,
        /// With whom.
        with: String,
        /// Its state.
        state: CallState,
    },
    /// The battery is like this now.
    Battery(Battery),
    /// The network is like this now.
    Network(Network),
    /// Time has passed. All of it only if `at` is `target`.
    Time {
        /// What it is now.
        at: Millis,
        /// Where it should go.
        target: Millis,
        /// The time of day now.
        clock: WallTime,
    },
    /// The clock shows this now.
    Clock(WallTime),
    /// The device is there now, or isn't.
    Device {
        /// Which.
        device: Device,
        /// Whether it is there.
        here: bool,
    },
    /// These faults are set now.
    Faults(Vec<Fault>),
    /// How everything is.
    Situation(Situation),
}

/// Why a command did nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldProblem {
    /// There is nobody with this name.
    NobodyCalled {
        /// The name.
        name: String,
        /// Who there is.
        people: Vec<String>,
    },
    /// The phone has no network, so it can't be called.
    NoNetwork,
    /// The device is taken away.
    Missing(Device),
    /// The phone is ringing for somebody else already. The caller hears that it is busy.
    Busy,
    /// They are in a call with the phone already.
    AlreadyTalking(String),
    /// There is no call, or none with them.
    NoCall,
    /// There are several calls. Say whose.
    WhichCall(Vec<String>),
    /// The call isn't in a state for that.
    NotNow(CallState),
    /// The text is empty or too long.
    BadText,
    /// A hidden number can't send a text.
    HiddenText,
    /// Too many texts are on their way already.
    TooManyTexts,
    /// The time follows the laptop's clock, so it can't be moved.
    ClockIsReal,
    /// This moment has passed.
    Passed {
        /// What time it is.
        at: Millis,
    },
    /// There is no such time.
    NoSuchTime,
}

struct Time(WallTime);

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.0.local();
        let DateTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        } = t;
        write!(
            f,
            "{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
        )
    }
}

struct State(CallState);

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            CallState::Starting => "starting",
            CallState::RingingThere => "ringing there",
            CallState::RingingHere => "ringing here",
            CallState::Active { .. } => "active",
            CallState::OnHold { .. } => "on hold",
            CallState::Ended { reason } => match reason {
                EndReason::HungUpHere => "ended: hung up here",
                EndReason::HungUpThere => "ended: hung up there",
                EndReason::Busy => "ended: busy",
                EndReason::NoAnswer => "ended: no answer",
                EndReason::Refused => "ended: refused",
                EndReason::NoNetwork => "ended: no network",
                EndReason::Failed => "ended: failed",
                EndReason::LineLost => "ended: line lost",
            },
        })
    }
}

fn here(here: bool) -> &'static str {
    if here { "there" } else { "missing" }
}

fn battery(f: &mut fmt::Formatter<'_>, battery: Battery) -> fmt::Result {
    write!(
        f,
        "battery: {}%{}",
        battery.level.get(),
        if battery.charging { ", charging" } else { "" }
    )
}

fn network(f: &mut fmt::Formatter<'_>, network: Network) -> fmt::Result {
    match network {
        Network::None => f.write_str("network: none"),
        Network::On { kind, strength } => write!(f, "network: {kind}, {}%", strength.get()),
    }
}

impl fmt::Display for WorldDone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Calling { call, from } => write!(f, "{call} from {from}: ringing here"),
            Self::TextArrived { from, .. } => write!(f, "text from {from}: arrived"),
            Self::TextWaits { from } => {
                write!(f, "text from {from}: on its way, comes later")
            }
            Self::Call { call, with, state } => write!(f, "{call} with {with}: {}", State(*state)),
            Self::Battery(state) => battery(f, *state),
            Self::Network(state) => network(f, *state),
            Self::Time { at, target, clock } if at == target => write!(f, "time: {}", Time(*clock)),
            Self::Time { at, target, clock } => {
                write!(
                    f,
                    "time: {}, {} ms to go",
                    Time(*clock),
                    target.since(*at).0
                )
            }
            Self::Clock(clock) => write!(f, "time: {}", Time(*clock)),
            Self::Device { device, here: is } => write!(f, "{device}: {}", here(*is)),
            Self::Faults(faults) if faults.is_empty() => f.write_str("no faults"),
            Self::Faults(faults) => {
                for (n, fault) in faults.iter().enumerate() {
                    write!(f, "{}{fault}", if n > 0 { "\n" } else { "" })?;
                }
                Ok(())
            }
            Self::Situation(all) => write!(f, "{all}"),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.on {
            FaultOn::Device(device) => write!(f, "requests to {device} ")?,
            FaultOn::Request(kind) => write!(f, "requests {kind} ")?,
        }
        f.write_str(match self.kind {
            FaultKind::Fails => "fail",
            FaultKind::Ignored => "are ignored",
            FaultKind::AnswerLost => "are done but not answered",
        })?;
        self.times
            .map_or(Ok(()), |times| write!(f, ", {times} more times"))
    }
}

impl fmt::Display for FromPhone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = match self.state {
            SentState::OnItsWay => "on its way",
            SentState::Delivered => "delivered",
            SentState::Failed => "failed",
        };
        write!(f, "to {}, {state}: {}", self.to, self.body)
    }
}

impl fmt::Display for Situation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = if self.mode == ClockMode::Manual {
            "moved by hand"
        } else {
            "real"
        };
        writeln!(
            f,
            "time: {} ({mode}, {} ms since the start)",
            Time(self.clock),
            self.at.0
        )?;
        battery(f, self.battery)?;
        writeln!(f)?;
        network(f, self.network)?;
        for device in &self.missing {
            write!(f, "\n{device}: missing")?;
        }
        for Live { with, call } in &self.calls {
            let way = if call.direction == Direction::Out {
                "to"
            } else {
                "from"
            };
            write!(f, "\n{} {way} {with}: {}", call.id, State(call.state))?;
        }
        if self.texts_waiting > 0 {
            write!(f, "\ntexts on their way: {}", self.texts_waiting)?;
        }
        for text in &self.texts_sent {
            // One line each, whatever it says.
            write!(f, "\ntext {}", text.to_string().replace('\n', " "))?;
        }
        for fault in &self.faults {
            write!(f, "\n{fault}")?;
        }
        if self.phones != 1 {
            write!(f, "\nphones connected: {}", self.phones)?;
        }
        Ok(())
    }
}

impl fmt::Display for WorldProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NobodyCalled { name, people } => {
                write!(
                    f,
                    "there is nobody called {name}, only {}",
                    people.join(", ")
                )
            }
            Self::NoNetwork => f.write_str("the phone has no network"),
            Self::Missing(device) => {
                write!(f, "the phone has no {device}: the device is taken away")
            }
            Self::Busy => f.write_str("busy: the phone is ringing for somebody else already"),
            Self::AlreadyTalking(who) => write!(f, "there is a call with {who} already"),
            Self::NoCall => f.write_str("there is no such call"),
            Self::WhichCall(with) => {
                write!(f, "there are several calls, say whose: {}", with.join(", "))
            }
            Self::NotNow(state) => write!(f, "not possible, the call is {}", State(*state)),
            Self::BadText => f.write_str("the text is empty or too long"),
            Self::HiddenText => f.write_str("a hidden number can't send a text"),
            Self::TooManyTexts => f.write_str("too many texts are on their way already"),
            Self::ClockIsReal => {
                f.write_str("the time follows the laptop's clock, so it can't be moved")
            }
            Self::Passed { at } => write!(
                f,
                "this moment has passed, it is {} ms since the start",
                at.0
            ),
            Self::NoSuchTime => f.write_str("there is no such time"),
        }
    }
}
