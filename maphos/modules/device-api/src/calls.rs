//! Calls: what can be asked, and the states of one.
//!
//! ```text
//! out:  starting ─> ringing there ─> active <─> on hold
//! in:   ringing here ──────────────> active <─> on hold
//! from every state ─> ended, with a reason
//! ```
use crate::{Millis, PhoneNumber, Tone};
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// The number of a call, given by the device. Later calls have higher ones, and none is used twice while the device
/// runs. A device that starts anew counts anew, so don't store it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CallId(pub u64);

impl fmt::Display for CallId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "call {}", self.0)
    }
}

/// What can be asked about calls.
///
/// Where a second call has to be put on hold first, the device does that itself, and reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallsRequest {
    /// Which calls are there? Answered with [`Answer::Calls`](crate::Answer::Calls).
    State,
    /// Calls somebody. An active call goes on hold. Answered with
    /// [`Answer::CallStarted`](crate::Answer::CallStarted), also if the call then ends at once.
    ///
    /// [`Error::NotNow`](crate::Error::NotNow) while another call is ringing, here or there.
    Start {
        /// Whom.
        number: PhoneNumber,
    },
    /// Answers a call that is ringing here. An active one goes on hold.
    ///
    /// [`Error::NotNow`](crate::Error::NotNow) while a call to somebody isn't answered yet, as that can't be held:
    /// hang it up first. [`Error::TooManyCalls`](crate::Error::TooManyCalls) if one is active and one on hold.
    Answer {
        /// Which one.
        call: CallId,
    },
    /// Ends a call in any state. For one that is ringing here this means refusing it.
    HangUp {
        /// Which one.
        call: CallId,
    },
    /// Puts the active call on hold.
    ///
    /// [`Error::NotNow`](crate::Error::NotNow) while another call is ringing here: a real modem has one command for
    /// "hold" and "hold, and answer the one that waits", so it would answer.
    /// [`Error::TooManyCalls`](crate::Error::TooManyCalls) if another one is on hold already. To change places, resume
    /// that one.
    Hold {
        /// Which one.
        call: CallId,
    },
    /// Goes on with a call on hold. An active one goes on hold in its place.
    ///
    /// [`Error::NotNow`](crate::Error::NotNow) while a call to somebody isn't answered yet, and while another call is
    /// ringing here, as with [`CallsRequest::Hold`].
    Resume {
        /// Which one.
        call: CallId,
    },
    /// Sends a key tone. Only in the active call.
    Tone {
        /// In which one.
        call: CallId,
        /// Which tone.
        tone: Tone,
    },
}

/// All calls that have not ended.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallsState {
    /// In the order of their numbers.
    pub calls: Vec<Call>,
}

/// A call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    /// Its number with the device.
    pub id: CallId,
    /// Who called whom.
    pub direction: Direction,
    /// The number at the other end. `None` if the caller hides it.
    pub number: Option<PhoneNumber>,
    /// How far it is.
    pub state: CallState,
}

/// Who called whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// This phone called.
    Out,
    /// This phone was called.
    In,
}

/// How far a call is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallState {
    /// The network looks for the other phone.
    Starting,
    /// The other phone rings.
    RingingThere,
    /// This phone rings, or the call waits behind another one.
    RingingHere,
    /// Both can talk.
    Active {
        /// When it was first answered. Stays the same through a hold.
        since: Millis,
    },
    /// Answered, but neither hears the other.
    OnHold {
        /// When it was first answered.
        since: Millis,
    },
    /// Over. This is the last report about it.
    Ended {
        /// Why.
        reason: EndReason,
    },
}

/// Why a call has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// The phone asked for it. From every state.
    HungUpHere,
    /// The other side ended it, or gave up before it was answered here.
    HungUpThere,
    /// The other side talks to somebody else. Only for calls that weren't answered there, as the next three.
    Busy,
    /// It rang there until the network gave up.
    NoAnswer,
    /// The other side didn't want it.
    Refused,
    /// There was no network to make it with.
    NoNetwork,
    /// It did not work, such as for a number nobody has. Also when the device doesn't know the reason.
    Failed,
    /// The connection broke during the call, or while it was ringing here.
    LineLost,
}

impl EndReason {
    /// All there are.
    pub const ALL: [Self; 8] = [
        Self::HungUpHere,
        Self::HungUpThere,
        Self::Busy,
        Self::NoAnswer,
        Self::Refused,
        Self::NoNetwork,
        Self::Failed,
        Self::LineLost,
    ];
}

impl CallState {
    /// Whether it is over.
    pub fn is_over(self) -> bool {
        matches!(self, Self::Ended { .. })
    }

    /// Whether both can talk now.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Active { .. })
    }

    /// Whether this phone called, and the other one hasn't answered.
    pub fn is_going_out(self) -> bool {
        matches!(self, Self::Starting | Self::RingingThere)
    }

    /// When it was answered, if it is active or on hold.
    pub fn since(self) -> Option<Millis> {
        match self {
            Self::Active { since } | Self::OnHold { since } => Some(since),
            _ => None,
        }
    }

    /// Whether `next` may come right after this one. The drawing at the top of this file.
    pub fn may_become(self, next: Self) -> bool {
        match (self, next) {
            (Self::Ended { .. }, _) => false,
            (from, Self::Ended { reason }) => from.may_end_by(reason),
            (Self::Starting, Self::RingingThere) => true,
            (Self::RingingThere | Self::RingingHere, Self::Active { .. }) => true,
            (Self::Active { since }, Self::OnHold { since: same })
            | (Self::OnHold { since }, Self::Active { since: same }) => since == same,
            _ => false,
        }
    }

    /// Whether a call in this state can end for this reason.
    pub fn may_end_by(self, reason: EndReason) -> bool {
        match reason {
            _ if self.is_over() => false,
            EndReason::HungUpHere | EndReason::Failed => true,
            EndReason::HungUpThere | EndReason::LineLost => !self.is_going_out(),
            EndReason::Busy | EndReason::NoAnswer | EndReason::Refused | EndReason::NoNetwork => {
                self.is_going_out()
            }
        }
    }
}

impl Call {
    /// Whether a call in this direction can be in this state at all.
    pub fn is_possible(&self) -> bool {
        match self.state {
            CallState::Starting | CallState::RingingThere => {
                self.direction == Direction::Out && self.number.is_some()
            }
            CallState::RingingHere => self.direction == Direction::In,
            CallState::Ended { reason } => match self.direction {
                Direction::In => CallState::RingingHere.may_end_by(reason),
                Direction::Out => self.number.is_some(),
            },
            CallState::Active { .. } | CallState::OnHold { .. } => {
                self.direction == Direction::In || self.number.is_some()
            }
        }
    }

    /// Whether this can be the first report about it.
    pub fn is_beginning(&self) -> bool {
        self.is_possible() && matches!(self.state, CallState::Starting | CallState::RingingHere)
    }
}
