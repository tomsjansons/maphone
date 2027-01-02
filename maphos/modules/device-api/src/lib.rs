//! What any phone can do, what it can report, and which order of it is allowed. See README.md.
//!
//! The phone connects to `device.sock` and speaks [`DeviceProtocol`]: it sends a [`Request`], and gets an [`Answered`] or
//! nothing. In between come [`Reported`]. [`Order`] checks that both sides keep to the rules.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

mod calls;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod order;
mod texts;
mod values;

pub use calls::{Call, CallId, CallState, CallsRequest, CallsState, Direction, EndReason};
#[cfg(feature = "fuzz")]
pub use fuzzing::{Choose, fuzz};
pub use order::{Broken, Order};
pub use texts::{
    IncomingText, MAX_TEXT, MAX_WAITING, Sender, SentState, SentText, TextId, TextsReport,
    TextsRequest, TextsState,
};
pub use values::{DateTime, Millis, NotValid, Percent, PhoneNumber, Tone, WallTime};

use core::fmt;
use serde::{Deserialize, Serialize};

/// The language of `device.sock`.
#[derive(Clone, Copy, Debug)]
pub enum DeviceProtocol {}

impl wire::Protocol for DeviceProtocol {
    type Request = Request;
    type Answer = Answered;
    type Report = Reported;
}

/// A part of the phone. Each of them can be missing, and can come and go.
///
/// Two things are no device, and never missing, as they belong to the connection: the time since the start in
/// [`Answered::at`] and [`Reported::at`], and the alarm of [`Request::WakeAt`]. So a phone can always count, and give up
/// waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    /// Telephone calls.
    Calls,
    /// Text messages.
    Texts,
    /// The battery.
    Battery,
    /// The connection to the telephone network.
    Network,
    /// The time of day.
    Time,
}

impl Device {
    /// All there are.
    pub const ALL: [Self; 5] = [
        Self::Calls,
        Self::Texts,
        Self::Battery,
        Self::Network,
        Self::Time,
    ];

    /// Its name, as in the messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Calls => "calls",
            Self::Texts => "texts",
            Self::Battery => "battery",
            Self::Network => "network",
            Self::Time => "time",
        }
    }
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What the phone can ask of a device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Of the calls.
    Calls(CallsRequest),
    /// Of the texts.
    Texts(TextsRequest),
    /// Of the battery.
    Battery(BatteryRequest),
    /// Of the network.
    Network(NetworkRequest),
    /// Of the clock.
    Time(TimeRequest),
    /// Wake me then, with [`Report::WakeUp`]. Answered with [`Answer::Done`]. Asked of no device, so it is never
    /// [`Error::Missing`].
    ///
    /// There is one alarm: a new one replaces the old one, and `None` takes it away. It rings once. If the moment has
    /// passed already, it rings at once. It belongs to the connection, and is gone with it.
    ///
    /// To be woken at a time of day, work out the moment from [`TimeState::clock`], and again when the clock is set.
    WakeAt {
        /// The moment, in the time of [`Answered::at`].
        at: Option<Millis>,
    },
}

/// What the battery can be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryRequest {
    /// How is it? Answered with [`Answer::Battery`].
    State,
}

/// What the network can be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkRequest {
    /// How is it? Answered with [`Answer::Network`].
    State,
}

/// What the clock can be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeRequest {
    /// What time of day is it? Answered with [`Answer::Time`].
    State,
}

/// The kinds of request, without their content. To say which of them should fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // Each is the request of the same name.
pub enum RequestKind {
    CallsState,
    CallStart,
    CallAnswer,
    CallHangUp,
    CallHold,
    CallResume,
    CallTone,
    TextsState,
    TextSend,
    TextTaken,
    BatteryState,
    NetworkState,
    TimeState,
    WakeAt,
}

impl RequestKind {
    /// All there are.
    pub const ALL: [Self; 14] = [
        Self::CallsState,
        Self::CallStart,
        Self::CallAnswer,
        Self::CallHangUp,
        Self::CallHold,
        Self::CallResume,
        Self::CallTone,
        Self::TextsState,
        Self::TextSend,
        Self::TextTaken,
        Self::BatteryState,
        Self::NetworkState,
        Self::TimeState,
        Self::WakeAt,
    ];

    /// Its name for people, as in scenarios.
    pub const fn name(self) -> &'static str {
        match self {
            Self::CallsState => "calls-state",
            Self::CallStart => "call-start",
            Self::CallAnswer => "call-answer",
            Self::CallHangUp => "call-hang-up",
            Self::CallHold => "call-hold",
            Self::CallResume => "call-resume",
            Self::CallTone => "call-tone",
            Self::TextsState => "texts-state",
            Self::TextSend => "text-send",
            Self::TextTaken => "text-taken",
            Self::BatteryState => "battery-state",
            Self::NetworkState => "network-state",
            Self::TimeState => "time-state",
            Self::WakeAt => "wake-at",
        }
    }
}

impl fmt::Display for RequestKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Request {
    /// The request for the whole state of a device. To be asked of each after connecting, and when one is back.
    pub fn state_of(device: Device) -> Self {
        match device {
            Device::Calls => Self::Calls(CallsRequest::State),
            Device::Texts => Self::Texts(TextsRequest::State),
            Device::Battery => Self::Battery(BatteryRequest::State),
            Device::Network => Self::Network(NetworkRequest::State),
            Device::Time => Self::Time(TimeRequest::State),
        }
    }

    /// Who has to do it. `None` for the alarm, which belongs to no device.
    pub fn device(&self) -> Option<Device> {
        match self {
            Self::Calls(_) => Some(Device::Calls),
            Self::Texts(_) => Some(Device::Texts),
            Self::Battery(_) => Some(Device::Battery),
            Self::Network(_) => Some(Device::Network),
            Self::Time(_) => Some(Device::Time),
            Self::WakeAt { .. } => None,
        }
    }

    /// Its kind.
    pub fn kind(&self) -> RequestKind {
        match self {
            Self::Calls(CallsRequest::State) => RequestKind::CallsState,
            Self::Calls(CallsRequest::Start { .. }) => RequestKind::CallStart,
            Self::Calls(CallsRequest::Answer { .. }) => RequestKind::CallAnswer,
            Self::Calls(CallsRequest::HangUp { .. }) => RequestKind::CallHangUp,
            Self::Calls(CallsRequest::Hold { .. }) => RequestKind::CallHold,
            Self::Calls(CallsRequest::Resume { .. }) => RequestKind::CallResume,
            Self::Calls(CallsRequest::Tone { .. }) => RequestKind::CallTone,
            Self::Texts(TextsRequest::State) => RequestKind::TextsState,
            Self::Texts(TextsRequest::Send { .. }) => RequestKind::TextSend,
            Self::Texts(TextsRequest::Taken { .. }) => RequestKind::TextTaken,
            Self::Battery(BatteryRequest::State) => RequestKind::BatteryState,
            Self::Network(NetworkRequest::State) => RequestKind::NetworkState,
            Self::Time(TimeRequest::State) => RequestKind::TimeState,
            Self::WakeAt { .. } => RequestKind::WakeAt,
        }
    }

    /// Whether this answer belongs to this request.
    pub fn fits(&self, answer: &Answer) -> bool {
        match self {
            Self::Calls(CallsRequest::State) => matches!(answer, Answer::Calls(_)),
            Self::Calls(CallsRequest::Start { .. }) => matches!(answer, Answer::CallStarted { .. }),
            Self::Texts(TextsRequest::State) => matches!(answer, Answer::Texts(_)),
            Self::Texts(TextsRequest::Send { .. }) => matches!(answer, Answer::TextSent { .. }),
            Self::Battery(BatteryRequest::State) => matches!(answer, Answer::Battery(_)),
            Self::Network(NetworkRequest::State) => matches!(answer, Answer::Network(_)),
            Self::Time(TimeRequest::State) => matches!(answer, Answer::Time(_)),
            Self::Calls(_) | Self::Texts(_) | Self::WakeAt { .. } => matches!(answer, Answer::Done),
        }
    }
}

/// An answer, and when it was given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answered {
    /// Time since the device started. Never goes back. The phone learns what time it is from here.
    pub at: Millis,
    /// What came of the request. `{"Ok": …}` or `{"Err": …}`.
    pub result: Result<Answer, Error>,
}

/// What a request can lead to. Which one belongs to which request says [`Request::fits`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// It is done.
    Done,
    /// The call has begun, and has this number. Its states come as reports.
    CallStarted {
        /// The number it got.
        call: CallId,
    },
    /// The network has taken the text. Whether it arrived comes as a report, or never.
    TextSent {
        /// The number it got.
        text: TextId,
    },
    /// The whole state of the calls.
    Calls(CallsState),
    /// The whole state of the texts.
    Texts(TextsState),
    /// The whole state of the battery.
    Battery(Battery),
    /// The whole state of the network.
    Network(Network),
    /// The whole state of the clock.
    Time(TimeState),
}

/// Why a request did not work. Nothing has changed then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    /// There is no such device.
    Missing,
    /// There is no such call or text, or not any more.
    Unknown,
    /// Not possible in the present state. Such as holding a call that is still ringing.
    NotNow,
    /// One call is active and one on hold already. The network can't do more.
    TooManyCalls,
    /// There is no network. For calls this is a [`EndReason::NoNetwork`] instead.
    NoNetwork,
    /// The text is empty, or longer than [`MAX_TEXT`].
    BadText,
    /// It went wrong, and the device doesn't say why.
    Failed,
}

/// A report, and when it was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reported {
    /// Time since the device started. Never goes back.
    pub at: Millis,
    /// What happened.
    pub report: Report,
}

/// What a device tells unasked. Always the whole new value, so a report that was missed does no harm for long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    /// This device is here now, after it was missing. Ask for its state.
    Here(Device),
    /// This device is missing now. Before that, every call has ended.
    Gone(Device),
    /// A call is new, or its state has changed.
    Call(Call),
    /// Something about texts.
    Texts(TextsReport),
    /// The battery changed.
    Battery(Battery),
    /// The network changed.
    Network(Network),
    /// The clock was set. Not sent for time that simply passes.
    ClockSet(WallTime),
    /// The moment of [`Request::WakeAt`] has come.
    WakeUp,
}

impl Report {
    /// Who tells it. `None` for the alarm, which belongs to no device.
    pub fn device(&self) -> Option<Device> {
        match self {
            Self::Here(device) | Self::Gone(device) => Some(*device),
            Self::Call(_) => Some(Device::Calls),
            Self::Texts(_) => Some(Device::Texts),
            Self::Battery(_) => Some(Device::Battery),
            Self::Network(_) => Some(Device::Network),
            Self::ClockSet(_) => Some(Device::Time),
            Self::WakeUp => None,
        }
    }
}

/// The battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    /// How full it is.
    pub level: Percent,
    /// Whether power is connected.
    pub charging: bool,
}

/// The telephone network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Network {
    /// Out of reach.
    None,
    /// Connected.
    On {
        /// Which kind.
        kind: NetworkKind,
        /// How well it is received.
        strength: Percent,
    },
}

/// The kinds of telephone network, from slow to fast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NetworkKind {
    /// GSM, GPRS, EDGE.
    #[serde(rename = "2g")]
    G2,
    /// UMTS, HSPA.
    #[serde(rename = "3g")]
    G3,
    /// LTE.
    #[serde(rename = "4g")]
    G4,
    /// NR.
    #[serde(rename = "5g")]
    G5,
}

impl fmt::Display for NetworkKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::G2 => "2G",
            Self::G3 => "3G",
            Self::G4 => "4G",
            Self::G5 => "5G",
        })
    }
}

/// The clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeState {
    /// The time of day at [`Answered::at`]. From then on the phone counts it itself.
    pub clock: WallTime,
}
