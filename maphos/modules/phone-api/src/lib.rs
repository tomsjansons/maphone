//! What the phone service shows a screen, and what a screen can ask of it. See README.md.
//!
//! A screen connects to `phone.sock` and speaks [`PhoneProtocol`]. It gets a [`Snapshot`] at once, and another whenever
//! something in it has changed. Each is complete: a screen needs to remember nothing.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use device_api::{
    Battery, CallId, DateTime, Device, Direction, EndReason, Error, Network, PhoneNumber, Sender,
    Tone,
};
use serde::{Deserialize, Serialize};

/// The language of `phone.sock`.
#[derive(Clone, Copy, Debug)]
pub enum PhoneProtocol {}

impl wire::Protocol for PhoneProtocol {
    type Request = Ask;
    /// `Ok` means that the phone goes about it. What comes of it is in the next snapshots.
    type Answer = Result<(), Refused>;
    type Report = Snapshot;
}

/// How many messages all threads of a snapshot hold together at most, so that it fits into one line.
pub const MAX_MESSAGES: usize = 100;
/// How many threads a snapshot holds at most.
pub const MAX_THREADS: usize = 50;
/// How many contacts a snapshot holds at most.
pub const MAX_CONTACTS: usize = 500;

/// Everything a screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Whether the phone is on. If it is off, the screen is black, whatever else is in here.
    pub power: Power,
    /// What the clock shows, to the minute: `second` is always 0, so that not every second is a change.
    /// `None` if the phone doesn't know.
    pub clock: Option<DateTime>,
    /// `None` if the phone doesn't know. [`Devices::battery`] says why.
    pub battery: Option<Battery>,
    /// `None` if the phone doesn't know. That is not the same as [`Network::None`].
    pub network: Option<Network>,
    /// Which devices work.
    pub devices: Devices,
    /// The calls that are going on, in the order they began. At most one is active.
    pub calls: Vec<ShownCall>,
    /// The last call that ended, until it is dismissed or the next one begins.
    pub last_ended: Option<EndedCall>,
    /// Texts, the newest thread first. At most [`MAX_THREADS`].
    pub threads: Vec<Thread>,
    /// The people the phone knows, in the order to show them. At most [`MAX_CONTACTS`].
    pub contacts: Vec<Contact>,
    /// What went wrong and wasn't dismissed yet, the newest last.
    pub problems: Vec<Problem>,
}

/// Whether the phone is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    /// On.
    On,
    /// Off, by the user or because the battery is empty.
    Off,
}

/// Whether each device works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Devices {
    /// Telephone calls.
    pub calls: Presence,
    /// Text messages.
    pub texts: Presence,
    /// The battery.
    pub battery: Presence,
    /// The telephone network.
    pub network: Presence,
    /// The clock.
    pub time: Presence,
}

impl Devices {
    /// All in the same condition, as at the start.
    pub fn all(presence: Presence) -> Self {
        Self {
            calls: presence,
            texts: presence,
            battery: presence,
            network: presence,
            time: presence,
        }
    }

    /// The one of this device.
    pub fn get(&self, device: Device) -> Presence {
        match device {
            Device::Calls => self.calls,
            Device::Texts => self.texts,
            Device::Battery => self.battery,
            Device::Network => self.network,
            Device::Time => self.time,
        }
    }

    /// Changes the one of this device.
    pub fn set(&mut self, device: Device, presence: Presence) {
        *match device {
            Device::Calls => &mut self.calls,
            Device::Texts => &mut self.texts,
            Device::Battery => &mut self.battery,
            Device::Network => &mut self.network,
            Device::Time => &mut self.time,
        } = presence;
    }
}

/// Whether a device works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// It was asked, and hasn't answered yet.
    Asking,
    /// It works.
    Here,
    /// This phone doesn't have one.
    Missing,
    /// It was here, and is lost. Perhaps it comes back.
    Gone,
}

/// Somebody at the other end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    /// The name from the contacts.
    pub name: Option<String>,
    /// The number. `None` if it is hidden.
    pub number: Option<PhoneNumber>,
}

impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.name, &self.number) {
            (Some(name), _) => f.write_str(name),
            (None, Some(number)) => write!(f, "{number}"),
            (None, None) => f.write_str("Hidden number"),
        }
    }
}

/// A call that is going on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownCall {
    /// Its number, for everything that can be asked about it.
    pub id: CallId,
    /// Who is at the other end.
    pub who: Who,
    /// Who called whom.
    pub direction: Direction,
    /// How far it is.
    pub state: ShownState,
}

/// How far a call is. As [`device_api::CallState`], but with its length, so that a screen needs no clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShownState {
    /// The network looks for the other phone.
    Starting,
    /// The other phone rings.
    RingingThere,
    /// This phone rings, or the call waits behind another one.
    RingingHere,
    /// Both can talk.
    Active {
        /// Whole seconds since it was answered.
        seconds: u64,
    },
    /// Answered, but on hold.
    OnHold {
        /// Whole seconds since it was answered.
        seconds: u64,
    },
}

/// A call that is over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedCall {
    /// The number it had.
    pub id: CallId,
    /// Who was at the other end.
    pub who: Who,
    /// Who called whom.
    pub direction: Direction,
    /// Why it ended. `None` if the phone lost the device, and can't know.
    pub reason: Option<EndReason>,
    /// How long it was answered, in whole seconds. `None` if it never was.
    pub seconds: Option<u64>,
}

impl EndedCall {
    /// Whether somebody called, and nobody here answered or refused it.
    pub fn is_missed(&self) -> bool {
        self.direction == Direction::In
            && self.seconds.is_none()
            && self.reason != Some(EndReason::HungUpHere)
    }
}

/// All texts with one other side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    /// With whom. Also the key of the thread. Only a number can be answered.
    pub with: Sender,
    /// The name from the contacts.
    pub name: Option<String>,
    /// How many haven't been read.
    pub unread: u32,
    /// The latest, the newest last.
    pub messages: Vec<Message>,
    /// Whether there are older ones that aren't in here.
    pub has_more: bool,
}

/// The number of a text with the phone. Not that of the device, and stays the same for ever.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MessageId(pub u64);

/// A text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Its number.
    pub id: MessageId,
    /// What it says.
    pub body: String,
    /// When it was sent, if the phone knew the time.
    pub time: Option<DateTime>,
    /// How far it is. Also says in which direction it went.
    pub state: MessageState,
}

/// How far a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageState {
    /// It came in.
    Received,
    /// The device hasn't answered yet.
    Sending,
    /// The network has it.
    Sent,
    /// It arrived.
    Delivered,
    /// It wasn't sent, or didn't arrive. Sending it again is safe.
    Failed,
    /// The device never said what became of it. Sending it again could deliver it twice.
    Unknown,
}

/// Somebody the phone knows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    /// The name.
    pub name: String,
    /// The number.
    pub number: PhoneNumber,
}

/// The number of a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProblemId(pub u64);

/// Something that went wrong, to be shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// Its number, for [`Ask::DismissProblem`].
    pub id: ProblemId,
    /// What did not work.
    pub action: Action,
    /// Why.
    pub why: Why,
}

/// What did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Calling somebody.
    Dial,
    /// Answering.
    Answer,
    /// Hanging up.
    HangUp,
    /// Putting on hold.
    Hold,
    /// Going on after a hold.
    Resume,
    /// Sending a key tone.
    Tone,
    /// Sending a text.
    SendText,
    /// Keeping something in the data folder.
    Store,
}

/// Why it did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The device said no.
    Device(Error),
    /// The device did not answer in time.
    NoAnswer,
    /// The device went away in the meantime.
    Gone,
    /// The data folder can't be written.
    Disk,
}

/// What a screen can ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// Call somebody. An active call goes on hold.
    Dial {
        /// Whom.
        number: PhoneNumber,
    },
    /// Answer a call that is ringing here. An active one goes on hold.
    Answer {
        /// Which one.
        call: CallId,
    },
    /// End a call in any state, or refuse it.
    HangUp {
        /// Which one.
        call: CallId,
    },
    /// Put the active call on hold.
    Hold {
        /// Which one.
        call: CallId,
    },
    /// Go on with a call on hold. An active one goes on hold in its place.
    Resume {
        /// Which one.
        call: CallId,
    },
    /// Send a key tone in the active call.
    Tone {
        /// In which one.
        call: CallId,
        /// Which.
        tone: Tone,
    },
    /// Send a text.
    SendText {
        /// To whom.
        to: PhoneNumber,
        /// What. Not empty, and at most [`device_api::MAX_TEXT`] characters.
        body: String,
    },
    /// Send a text again that failed, or whose fate is unknown.
    SendAgain {
        /// Which one.
        message: MessageId,
    },
    /// The user has seen this thread.
    MarkRead {
        /// Which one.
        with: Sender,
    },
    /// The user has seen that this call ended.
    DismissEnded {
        /// Which one, so that a newer one isn't dismissed by mistake.
        call: CallId,
    },
    /// The user has seen this problem.
    DismissProblem {
        /// Which one.
        problem: ProblemId,
    },
    /// Turn the phone off.
    TurnOff,
    /// Turn it on again. Works only while it is off.
    TurnOn,
}

/// Why the phone doesn't even try.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refused {
    /// The phone is off, and the battery may be empty.
    Off,
    /// This device doesn't work. The snapshot says more.
    NoDevice(Device),
    /// There is no such call, text, thread or problem, or not any more.
    Unknown,
    /// Not possible in the present state.
    NotNow,
    /// The text is empty or too long.
    BadText,
    /// It can't be written to the data folder. So a new text is gone, and one to send again is as it was before.
    NotStored,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("the phone is off"),
            Self::NoDevice(device) => write!(f, "the phone has no {device} now"),
            Self::Unknown => f.write_str("there is no such thing any more"),
            Self::NotNow => f.write_str("that isn't possible now"),
            Self::BadText => f.write_str("the text is empty or too long"),
            Self::NotStored => f.write_str("the phone can't store it"),
        }
    }
}

impl Snapshot {
    /// A phone that was just started and knows nothing yet.
    pub fn starting() -> Self {
        Self {
            power: Power::On,
            clock: None,
            battery: None,
            network: None,
            devices: Devices::all(Presence::Asking),
            calls: Vec::new(),
            last_ended: None,
            threads: Vec::new(),
            contacts: Vec::new(),
            problems: Vec::new(),
        }
    }
}
