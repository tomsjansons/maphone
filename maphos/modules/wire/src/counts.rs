//! When is it quiet? The rule from `maphos/README.md`.
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// What one program has sent and handled so far.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    /// Who tells this.
    pub program: String,
    /// Its connections to other programs, but not those to `sim`.
    pub links: Vec<LinkCounts>,
    /// Programs it should be connected to, but isn't.
    pub missing: Vec<String>,
}

/// One end of one connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkCounts {
    /// The name both ends use for it.
    pub link: String,
    /// The program at the other end.
    pub with: String,
    /// Messages given to the connection, whether or not they have arrived.
    pub sent: u64,
    /// Messages completely handled: everything they caused has been sent.
    pub handled: u64,
}

/// Something that isn't quiet yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Busy {
    /// Who is busy.
    pub program: String,
    /// With what.
    pub why: WhyBusy,
}

/// Why a program counts as busy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyBusy {
    /// It did not tell its counts.
    Silent,
    /// It isn't connected to this program, but should be.
    NotConnected(String),
    /// Only one end knows of the connection with this program.
    HalfConnected(String),
    /// It hasn't handled everything from this program.
    Behind {
        /// Who sent the messages.
        from: String,
        /// How many it sent.
        sent: u64,
        /// How many are handled.
        handled: u64,
    },
    /// Its counts moved between the two rounds.
    Moving,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ", self.program)?;
        match &self.why {
            WhyBusy::Silent => write!(f, "doesn't answer"),
            WhyBusy::NotConnected(to) => write!(f, "isn't connected to {to}"),
            WhyBusy::HalfConnected(to) => write!(f, "is only half connected to {to}"),
            WhyBusy::Behind {
                from,
                sent,
                handled,
            } => {
                write!(f, "has handled {handled} of {sent} messages from {from}")
            }
            WhyBusy::Moving => write!(f, "is still working"),
        }
    }
}

/// Who is still busy, judged by two rounds of asking all `programs` one after the other. Empty means quiet.
///
/// Two rounds are needed because the programs aren't asked at the same moment.
pub fn quiet(programs: &[&str], before: &[Counts], now: &[Counts]) -> Vec<Busy> {
    let mut busy = Vec::new();
    for program in programs {
        let mut note = |why| {
            busy.push(Busy {
                program: (*program).to_owned(),
                why,
            })
        };
        let Some(mine) = now.iter().find(|c| c.program == *program) else {
            note(WhyBusy::Silent);
            continue;
        };
        for to in &mine.missing {
            note(WhyBusy::NotConnected(to.clone()));
        }
        for end in &mine.links {
            let mut others = now
                .iter()
                .filter(|c| c.program != *program)
                .flat_map(|c| &c.links)
                .filter(|other| other.link == end.link);
            match (others.next(), others.next()) {
                (Some(other), None) if other.sent == end.handled => {}
                (Some(other), None) => note(WhyBusy::Behind {
                    from: end.with.clone(),
                    sent: other.sent,
                    handled: end.handled,
                }),
                _ => note(WhyBusy::HalfConnected(end.with.clone())),
            }
        }
        if before.iter().find(|c| c.program == *program) != Some(mine) {
            note(WhyBusy::Moving);
        }
    }
    busy
}
