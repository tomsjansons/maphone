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
    /// What it should be connected to, but isn't. Each is the name it uses for the other end, as in [`LinkCounts::with`].
    pub missing: Vec<String>,
}

/// One end of one connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkCounts {
    /// The name both ends use for it.
    pub link: String,
    /// Who is at the other end, as this end calls it: the name from the hello, or for who connected, the name of the
    /// socket. Only [`Running`] says which program that is.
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
    /// It isn't connected to this, but should be.
    NotConnected(String),
    /// Only one end knows of the connection with this.
    HalfConnected(String),
    /// It hasn't handled everything from there.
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

/// A program that should be running now, as only the one who asks knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    /// Its name, as in its counts and its hello.
    pub program: String,
    /// The sockets it listens on. Who connects to it knows only these names, and not who is behind them.
    pub serves: Vec<String>,
}

impl Running {
    /// For example `Running::new("world", &["device", "world"])`.
    pub fn new(program: &str, serves: &[&str]) -> Self {
        Self {
            program: program.to_owned(),
            serves: serves.iter().map(|name| (*name).to_owned()).collect(),
        }
    }

    /// Whether a program at the other end of a connection means this one by `peer`.
    fn is(&self, peer: &str) -> bool {
        self.program == peer || self.serves.iter().any(|name| name == peer)
    }
}

/// Who is still busy, judged by two rounds of asking all `running` programs one after the other. Empty means quiet.
///
/// `running` is the whole truth about which programs matter. Connections to others are ignored, whether they are missing or
/// left over, so it can be quiet while a program is stopped on purpose.
///
/// Two rounds are needed because the programs aren't asked at the same moment.
pub fn quiet(running: &[Running], before: &[Counts], now: &[Counts]) -> Vec<Busy> {
    let named = |peer: &str| running.iter().find(|who| who.is(peer));
    let mut busy = Vec::new();
    for me in running {
        let mut note = |why| {
            busy.push(Busy {
                program: me.program.clone(),
                why,
            })
        };
        let Some(mine) = counts_of(me, now) else {
            note(WhyBusy::Silent);
            continue;
        };
        for to in mine.missing.iter().filter(|to| named(to).is_some()) {
            note(WhyBusy::NotConnected(to.clone()));
        }
        for end in &mine.links {
            let Some(peer) = named(&end.with) else {
                continue;
            };
            // The other end must mean this connection, and this program by it.
            let mut others = counts_of(peer, now)
                .into_iter()
                .filter(|_| peer != me)
                .flat_map(|c| &c.links)
                .filter(|other| other.link == end.link && me.is(&other.with));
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
        if counts_of(me, before) != Some(mine) {
            note(WhyBusy::Moving);
        }
    }
    busy
}

fn counts_of<'a>(who: &Running, round: &'a [Counts]) -> Option<&'a Counts> {
    round.iter().find(|counts| counts.program == who.program)
}
