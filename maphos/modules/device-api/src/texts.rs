//! Text messages.
use crate::{PhoneNumber, WallTime};
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// The longest text, in characters. Ten parts of a long SMS with the small alphabet.
pub const MAX_TEXT: usize = 1530;
/// How many texts a device keeps for the phone at most. So the whole state fits into one line.
pub const MAX_WAITING: usize = 100;

/// The number of a text, given by the device. Unique as long as [`TextsState::started`] stays the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextId(pub u64);

/// What can be asked about texts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextsRequest {
    /// What came, and what became of those sent? Answered with [`Answer::Texts`](crate::Answer::Texts).
    State,
    /// Sends a text. Answered with [`Answer::TextSent`](crate::Answer::TextSent).
    ///
    /// **No answer means: nobody knows.** It may have been sent. Sending it again by itself could deliver it twice.
    Send {
        /// To whom.
        to: PhoneNumber,
        /// What. At most [`MAX_TEXT`] characters, and not empty.
        body: String,
    },
    /// The phone has stored this incoming text, so the device may forget it.
    Taken {
        /// Which one.
        text: TextId,
    },
}

/// What is told about texts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextsReport {
    /// One came. The device keeps it until [`TextsRequest::Taken`], so none is lost when the phone isn't running.
    Received(IncomingText),
    /// One that was sent has arrived. Not every network tells this.
    Delivered {
        /// Which one.
        text: TextId,
    },
    /// One that was sent won't arrive.
    Failed {
        /// Which one.
        text: TextId,
    },
}

/// Everything the device knows about texts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextsState {
    /// Another number than last time means that the device started anew: numbers of texts that were stored before
    /// mean nothing any more.
    pub started: u64,
    /// Those that came and weren't [`Taken`](TextsRequest::Taken) yet, in the order they came.
    /// At most [`MAX_WAITING`]. They were reported before, if somebody was there to hear it.
    pub waiting: Vec<IncomingText>,
    /// What became of the last ones sent. Not a complete list: a device may forget, or never know.
    pub sent: Vec<SentText>,
}

/// A text that came.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingText {
    /// Its number with the device.
    pub id: TextId,
    /// Who sent it.
    pub from: Sender,
    /// What it says.
    pub body: String,
    /// When the network got it. May be long ago, if the phone was out of reach.
    pub sent: WallTime,
}

/// Who sent a text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sender {
    /// A phone. Can be answered.
    Number(PhoneNumber),
    /// A company that shows a name. Can't be answered.
    Name(String),
}

/// A text that was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentText {
    /// Its number with the device.
    pub id: TextId,
    /// How far it is.
    pub state: SentState,
}

/// How far a sent text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentState {
    /// The network has it. It may stay like this for ever.
    OnItsWay,
    /// It arrived.
    Delivered,
    /// It won't arrive.
    Failed,
}
