//! What must hold for any bytes.
use crate::chance::Bytes;
use crate::*;
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

type Any = Line<serde_json::Value, serde_json::Value, serde_json::Value>;

/// Three targets in one: reading lines, cutting them in any place, and the rule for quiet.
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    match bytes.below(3) {
        0 => read(data.get(1..).unwrap_or(&[])),
        1 => cut(&mut bytes),
        _ => asked_while_working(&mut bytes, quiet).expect("the rule for quiet holds"),
    }
}

fn read(data: &[u8]) {
    let _ = id_of(data);
    if let Ok(line) = decode::<Any>(data) {
        let again = encode(&line).expect("what was read can be written");
        assert_eq!(decode::<Any>(&again).as_ref(), Ok(&line));
        assert_eq!(
            again.iter().filter(|b| **b == b'\n').count(),
            1,
            "one message is one line"
        );
    }
}

/// However the bytes are cut, the same lines come out.
fn cut(bytes: &mut Bytes<'_>) {
    let step = usize::from(bytes.below(9)) + 1;
    let data = bytes.take(usize::MAX);
    let whole = Lines::new().push(data);
    let mut lines = Lines::new();
    let parts: Vec<_> = data
        .chunks(step)
        .flat_map(|part| lines.push(part))
        .collect();
    assert_eq!(whole, parts);
}

type Rule = fn(&[Running], &[Counts], &[Counts]) -> Vec<Busy>;

const NAMES: [&str; 3] = ["a", "b", "c"];
/// What the others call them: by the name of their socket.
const SOCKETS: [&str; 3] = ["a-socket", "b-socket", "c-socket"];
/// Who connects to whom.
const PAIRS: [(usize, usize); 3] = [(0, 1), (1, 2), (0, 2)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The other end has connected, and this one hasn't noticed.
    NotYet,
    Open,
    Closed,
}

#[derive(Clone, Copy, Debug)]
struct End {
    program: usize,
    state: State,
    sent: u64,
    handled: u64,
}

/// A connection. The first end is the one that connected.
#[derive(Clone, Copy, Debug)]
struct Pipe([End; 2]);

impl Pipe {
    fn new((from, to): (usize, usize)) -> Self {
        let end = |program, state| End {
            program,
            state,
            sent: 0,
            handled: 0,
        };
        Self([end(from, State::Open), end(to, State::NotYet)])
    }

    fn is_between(&self, pair: (usize, usize)) -> bool {
        (self.0[0].program, self.0[1].program) == pair
    }

    /// Both ends know it, and everything sent was handled.
    fn rests(&self) -> bool {
        let [a, b] = self.0;
        a.state == State::Open
            && b.state == State::Open
            && (a.sent, b.sent) == (b.handled, a.handled)
    }

    /// Nobody will do anything because of it any more.
    fn is_over(&self) -> bool {
        self.0.iter().all(|end| end.state == State::Closed)
    }
}

/// What really goes on, which `quiet` can't see.
#[derive(Debug, Default)]
struct Programs {
    pipes: Vec<Pipe>,
}

impl Programs {
    /// Whether nothing is on its way now between the first `listed` programs: no message, and no connection that comes or goes.
    fn rest(&self, listed: usize) -> bool {
        PAIRS.iter().filter(|(_, to)| *to < listed).all(|pair| {
            let mut all = self
                .pipes
                .iter()
                .filter(|pipe| pipe.is_between(*pair) && !pipe.is_over());
            all.next().is_some_and(Pipe::rests) && all.next().is_none()
        })
    }

    fn counts(&self, me: usize) -> Counts {
        let mut links = Vec::new();
        for (number, pipe) in self.pipes.iter().enumerate() {
            for (side, end) in pipe.0.iter().enumerate() {
                if end.program == me && end.state == State::Open {
                    let other = pipe.0[1 - side].program;
                    links.push(LinkCounts {
                        link: alloc::format!("{number}"),
                        // Who connects knows the socket, and the other end knows the name from the hello.
                        with: [SOCKETS, NAMES][side][other].to_owned(),
                        sent: end.sent,
                        handled: end.handled,
                    });
                }
            }
        }
        let missing = PAIRS
            .iter()
            .filter(|(from, _)| *from == me)
            .filter(|pair| self.connected(**pair).is_none())
            .map(|(_, to)| SOCKETS[*to].to_owned());
        Counts {
            program: NAMES[me].to_owned(),
            links,
            missing: missing.collect(),
        }
    }

    /// The connection that `from` has to `to`, whether or not `to` knows it.
    fn connected(&self, pair: (usize, usize)) -> Option<usize> {
        self.pipes
            .iter()
            .position(|pipe| pipe.is_between(pair) && pipe.0[0].state == State::Open)
    }

    /// One program does one thing.
    fn act(&mut self, bytes: &mut Bytes<'_>) {
        let pair = PAIRS[usize::from(bytes.below(3))];
        let what = bytes.below(16);
        // Connections are noticed in the order they were made.
        let waiting = self
            .pipes
            .iter()
            .position(|pipe| pipe.is_between(pair) && pipe.0[1].state == State::NotYet);
        if let (Some(waiting), 0..=7) = (waiting, what) {
            self.pipes[waiting].0[1].state = State::Open;
            return;
        }
        let Some(place) = self.connected(pair) else {
            // The first end has noticed the loss. The second one may still have to.
            let old = self.pipes.iter_mut().filter(|pipe| pipe.is_between(pair));
            if let (Some(old), 0..=3) = (old.last(), what) {
                if old.0[1].state == State::Open {
                    old.0[1].state = State::Closed;
                }
            } else {
                self.pipes.push(Pipe::new(pair));
            }
            return;
        };
        let side = usize::from(bytes.below(2));
        let (me, other) = (self.pipes[place].0[side], self.pipes[place].0[1 - side]);
        match what {
            _ if me.state != State::Open => {}
            0 => self.pipes[place].0[side].state = State::Closed,
            1..=3 => self.pipes[place].0[side].sent += 1,
            _ if me.handled < other.sent => {
                // What a message causes is sent before it counts as handled.
                if what < 12
                    && let Some(next) = bytes.pick(&PAIRS)
                    && let Some(next) = self.connected(*next)
                    && let Some(end) = self.pipes[next]
                        .0
                        .iter_mut()
                        .find(|end| end.program == me.program && end.state == State::Open)
                {
                    end.sent += 1;
                }
                self.pipes[place].0[side].handled += 1;
            }
            _ => {}
        }
    }
}

/// Three programs work while they are asked one after the other. The last one may be one that `sim` doesn't list.
/// - Told to be quiet means that at some moment between the two rounds nothing was on its way.
/// - If nothing happened during both rounds and nothing is on its way, it is told.
fn asked_while_working(bytes: &mut Bytes<'_>, rule: Rule) -> Result<(), String> {
    let listed = 2 + usize::from(bytes.below(2));
    let running: Vec<Running> = (0..listed)
        .map(|me| Running::new(NAMES[me], &[SOCKETS[me]]))
        .collect();
    let mut programs = Programs::default();
    let (mut before, mut now): (Vec<Counts>, Vec<Counts>) = (Vec::new(), Vec::new());
    // Whether it rested at some moment since the end of the last round, and before the first question of this one.
    let (mut rested, mut rested_before) = (false, false);
    // How many questions in a row nothing has happened for.
    let mut still = 0;
    while !bytes.is_empty() {
        if bytes.below(3) == 0 {
            programs.act(bytes);
            still = 0;
            if now.is_empty() {
                rested |= programs.rest(listed);
            }
            continue;
        }
        if now.is_empty() {
            rested_before = rested;
        }
        now.push(programs.counts(now.len()));
        still += 1;
        if now.len() < listed {
            continue;
        }
        let busy = rule(&running, &before, &now);
        if busy.is_empty() && !rested_before {
            return Err(alloc::format!(
                "not quiet at any moment between {before:?} and {now:?}: {programs:?}"
            ));
        }
        if !busy.is_empty() && still >= 2 * listed && programs.rest(listed) {
            return Err(alloc::format!("nothing is on its way, but {busy:?}"));
        }
        before = core::mem::take(&mut now);
        rested = programs.rest(listed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn breaks(rule: Rule) -> bool {
        let mut broken = false;
        crate::chance::seeded(20_000, 200, |data| {
            broken = broken || asked_while_working(&mut Bytes::new(data), rule).is_err();
        });
        broken
    }

    #[test]
    fn it_catches_wrong_rules() {
        assert!(!breaks(quiet), "the real rule holds");
        assert!(breaks(|all, _, now| quiet(all, now, now)), "one round");
        let never: Rule = |all, _, now| quiet(all, &[], now);
        assert!(breaks(never), "never quiet");
        let forgives_half: Rule = |all, before, now| {
            let mut busy = quiet(all, before, now);
            busy.retain(|busy| !matches!(busy.why, WhyBusy::HalfConnected(_)));
            busy
        };
        assert!(breaks(forgives_half), "half open is fine");
        let forgives_missing: Rule = |all, before, now| {
            let mut busy = quiet(all, before, now);
            busy.retain(|busy| !matches!(busy.why, WhyBusy::NotConnected(_)));
            busy
        };
        assert!(breaks(forgives_missing), "missing is fine");
    }
}
