//! Plays a scenario. It is told what came of the last step, and says the next one.
use crate::command::{Act, Command, Deed, Line, Program, Window};
use crate::expect::{Expect, Mismatch};
use crate::times::Span;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;
use device_api::Millis;
use sim_api::{
    ScreenCommand, ScreenDone, ScreenProblem, Target, WorldCommand, WorldDone, WorldProblem,
};

/// What came of the last step.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // There is one of these at a time, not a list of them.
pub enum Event {
    /// Nothing yet. The first event of a run, and only that.
    Begin,
    /// All is quiet now. For [`Next::Quiet`].
    Quiet,
    /// The reply of the world. For [`Next::World`].
    World(Result<WorldDone, WorldProblem>),
    /// The reply of the screen. For [`Next::Screen`].
    Screen(Result<ScreenDone, ScreenProblem>),
    /// The log was shown. For [`Next::Log`].
    Logged,
    /// The program was killed or started. For [`Next::Program`].
    Program,
    /// So much real time has passed. For [`Next::Sleep`].
    Slept,
    /// It didn't work at all: it doesn't get quiet, a program doesn't answer, the log can't be read. Says why.
    Trouble(String),
}

/// What to do now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Wait until all is quiet.
    Quiet,
    /// Send this to the world.
    World(WorldCommand),
    /// Send this to a screen.
    Screen(Window, ScreenCommand),
    /// Show the log.
    Log,
    /// Kill this program, and wait until the others have noticed. Or start it, without waiting for more.
    Program(Deed, Program),
    /// Let so much real time pass. Only if the clock of the world is the real one, which nobody can move.
    Sleep(Millis),
    /// Nothing more. This is how it went.
    End(Result<(), Failed>),
}

/// What a step brings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// A command that has worked, to be shown.
    pub told: Option<Told>,
    /// What to do now.
    pub next: Next,
}

/// A command that has worked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// The command.
    pub line: Line,
    /// What it did.
    pub done: Done,
}

/// What a command did.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // There is one of these at a time, not a list of them.
pub enum Done {
    /// Something in the world. For time it is the last reply, when all of it has passed.
    World(WorldDone),
    /// Something on a screen. For a tree, [`Act::Tree`] says whether it should be shown as JSON.
    Screen(ScreenDone),
    /// It is as expected.
    AsExpected,
    /// It is so after waiting this long.
    After(Millis),
    /// The log was shown.
    Logged,
    /// The program was killed or started.
    Program(Deed),
    /// So much real time has passed.
    Slept(Millis),
}

/// The command that failed. Nothing after it was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// The command. `None` if it was before the first one.
    pub line: Option<Line>,
    /// Why.
    pub why: Why,
}

/// Why a command failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The world says no.
    World(WorldProblem),
    /// The screen says no.
    Screen(ScreenProblem),
    /// The screen isn't as expected.
    Mismatch(Mismatch),
    /// The same, after waiting this long.
    Waited(Millis, Mismatch),
    /// Anything else.
    Trouble(String),
}

/// After so many things that were due within one command, something is going round in circles. A day with one each
/// second has fewer.
const MOST_STOPS: u32 = 100_000;

/// With the real clock, `wait` looks this often at most.
const MOST_LOOKS: u32 = 600;
/// And not more often than this. Somebody who waits for a screen doesn't notice it.
const SHORTEST_NAP: Millis = Millis(100);

/// A scenario that is played.
///
/// It stops at the first command that fails. It always comes to an end: each command has a limit to what it does.
#[derive(Clone, Debug)]
pub struct Run {
    /// The command being done is the first.
    lines: VecDeque<Line>,
    doing: Doing,
    pub(crate) most_stops: u32,
    pub(crate) most_looks: u32,
}

#[derive(Clone, Debug)]
enum Doing {
    /// Nothing was said yet.
    Nothing,
    /// The last command is done, and its effects settle.
    Settling,
    /// Waits for the reply to a command that is a single step.
    Asked,
    /// Waits for the world to move the time. `None` if it is the first move of this command.
    Moving(Option<Moved>),
    /// The time was moved, and the effects settle.
    Pausing(Moved),
    /// Looks whether what it waits for is there.
    Looking(Waited),
    /// The clock is real, so time passes by itself. So much of it with this sleep.
    Sleeping(Millis),
    /// That has passed, and the effects settle.
    Waking(Millis),
    Ended(Result<(), Failed>),
}

/// How far `wait` has come.
#[derive(Clone, Copy, Debug)]
enum Waited {
    /// No time has passed yet.
    Not,
    /// The time was moved.
    Moved(Moved),
    /// The clock is real, and it has slept so long in all.
    Slept(Millis),
}

/// How far the time has come.
#[derive(Clone, Copy, Debug)]
struct Moved {
    from: Millis,
    at: Millis,
    target: Millis,
    stops: u32,
}

impl Run {
    /// To play these, one after the other. A single command of `sim` is a run too.
    pub fn new(lines: impl IntoIterator<Item = Line>) -> Self {
        Self {
            lines: lines.into_iter().collect(),
            doing: Doing::Nothing,
            most_stops: MOST_STOPS,
            most_looks: MOST_LOOKS,
        }
    }

    /// Takes what came of the last step, and says the next one. After [`Next::End`] it only repeats that.
    pub fn step(&mut self, event: Event) -> Turn {
        let doing = core::mem::replace(&mut self.doing, Doing::Settling);
        match (doing, event) {
            (Doing::Ended(result), _) => self.end(result),
            (_, Event::Trouble(why)) => self.fail(Why::Trouble(why)),
            // A phone that has only just connected isn't noticed until it is quiet.
            (Doing::Nothing, Event::Begin) => match self.lines.front().map(|line| &line.command) {
                // It may be the one that keeps it from getting quiet.
                Some(Command::Program(..)) => self.begin(),
                _ => next(Next::Quiet),
            },
            (Doing::Settling, Event::Quiet) => self.begin(),
            (Doing::Asked, Event::World(reply)) => match reply {
                Ok(done) => self.answered(Done::World(done)),
                Err(why) => self.fail(Why::World(why)),
            },
            (Doing::Asked, Event::Screen(reply)) => match reply {
                Ok(done) => self.screen_done(done),
                Err(why) => self.fail(Why::Screen(why)),
            },
            (Doing::Asked, Event::Logged) => self.answered(Done::Logged),
            (Doing::Asked, Event::Program) => match self.lines.front().map(|line| &line.command) {
                Some(Command::Program(deed, _)) => self.done(Done::Program(*deed)),
                _ => self.fail(Why::Trouble("no program should have been touched".into())),
            },
            (Doing::Moving(before), Event::World(reply)) => match reply {
                Ok(WorldDone::Time { at, target, clock }) => {
                    self.moved(before, at, target, WorldDone::Time { at, target, clock })
                }
                Ok(other) => self.fail(Why::Trouble(format!(
                    "the world should have moved the time, but says \"{other}\""
                ))),
                Err(WorldProblem::ClockIsReal) if before.is_none() => self.sleep(Millis(0)),
                Err(why) => self.fail(Why::World(why)),
            },
            (Doing::Sleeping(slept), Event::Slept) => self.slept(slept),
            (Doing::Waking(slept), Event::Quiet) => self.look(Waited::Slept(slept)),
            (Doing::Pausing(moved), Event::Quiet) => self.go_on(moved),
            (Doing::Looking(waited), Event::Screen(reply)) => match reply {
                Ok(done) => self.looked(waited, &done),
                Err(why) => self.fail(Why::Screen(why)),
            },
            (_, event) => self.fail(Why::Trouble(format!(
                "this doesn't answer what was asked: {event:?}"
            ))),
        }
    }

    fn begin(&mut self) -> Turn {
        let Some(line) = self.lines.front() else {
            return self.end(Ok(()));
        };
        let (doing, step) = match &line.command {
            Command::World(WorldCommand::TimeBy { by }) => (
                Doing::Moving(None),
                Next::World(WorldCommand::TimeBy { by: *by }),
            ),
            Command::World(command) => (Doing::Asked, Next::World(command.clone())),
            Command::Log => (Doing::Asked, Next::Log),
            Command::Program(deed, program) => (Doing::Asked, Next::Program(*deed, *program)),
            Command::Screen(window, act) => {
                let (doing, command) = match act {
                    Act::Tree { style, .. } => {
                        (Doing::Asked, ScreenCommand::Tree { style: *style })
                    }
                    Act::Screenshot { file } => (
                        Doing::Asked,
                        ScreenCommand::Screenshot { file: file.clone() },
                    ),
                    Act::Tap(target) => (Doing::Asked, ScreenCommand::Tap(target.clone())),
                    Act::Press(key) => (Doing::Asked, ScreenCommand::Press(*key)),
                    Act::Type { text } => {
                        (Doing::Asked, ScreenCommand::Type { text: text.clone() })
                    }
                    Act::Expect(what) => (Doing::Asked, what.question()),
                    Act::Wait { what, .. } => (Doing::Looking(Waited::Not), what.question()),
                };
                (doing, Next::Screen(*window, command))
            }
        };
        self.doing = doing;
        next(step)
    }

    fn act(&self) -> Option<&Act> {
        match &self.lines.front()?.command {
            Command::Screen(_, act) => Some(act),
            Command::World(_) | Command::Log | Command::Program(..) => None,
        }
    }

    fn screen_done(&mut self, done: ScreenDone) -> Turn {
        match (self.act(), &done) {
            (Some(Act::Expect(what)), _) => match judge(what, &done) {
                Ok(Ok(())) => self.done(Done::AsExpected),
                Ok(Err(mismatch)) => self.fail(Why::Mismatch(mismatch)),
                Err(why) => self.fail(why),
            },
            // By position it may be on purpose, and a recording has such taps too. By label it never is.
            (
                Some(Act::Tap(Target::Label(label) | Target::WithRole { label, .. })),
                ScreenDone::Tapped { label: None, .. },
            ) => {
                let why = ScreenProblem::NotTappable {
                    label: label.clone(),
                };
                self.fail(Why::Screen(why))
            }
            _ => self.answered(Done::Screen(done)),
        }
    }

    /// A reply that says that it worked. If it belongs to another command, nobody knows what has happened.
    fn answered(&mut self, done: Done) -> Turn {
        let fits = self.lines.front();
        if fits.is_some_and(|line| fits_to(&line.command, &done)) {
            return self.done(done);
        }
        self.fail(Why::Trouble(format!(
            "this answer belongs to another command, so nobody knows whether it was done: \"{done}\""
        )))
    }

    /// The reply of the world after moving the time.
    fn moved(
        &mut self,
        before: Option<Moved>,
        at: Millis,
        target: Millis,
        reply: WorldDone,
    ) -> Turn {
        let by = match self.lines.front().map(|line| &line.command) {
            Some(Command::World(WorldCommand::TimeBy { by })) => *by,
            Some(Command::Screen(_, Act::Wait { within, .. })) => *within,
            _ => Millis(0),
        };
        let before = before.unwrap_or(Moved {
            // So much before the target. Only so far is it known where it began.
            from: target.since(by),
            at: target.since(by),
            target,
            stops: 0,
        });
        let moved = Moved {
            at,
            stops: before.stops.saturating_add(1),
            ..before
        };
        if target != before.target || at < before.at || at > target {
            return self.fail(Why::Trouble(format!(
                "the time should go from {} to {} ms, but the world says {} of {} ms",
                before.at.0, before.target.0, at.0, target.0
            )));
        }
        if at == target && self.act().is_none() {
            return self.done(Done::World(reply));
        }
        if moved.stops > self.most_stops {
            return self.fail(Why::Trouble(format!(
                "after {} things that were due, only {} of {} have passed. Something happens again and again",
                self.most_stops,
                Span(at.since(moved.from)),
                Span(by)
            )));
        }
        self.doing = Doing::Pausing(moved);
        next(Next::Quiet)
    }

    /// The time was moved, and all is quiet.
    fn go_on(&mut self, moved: Moved) -> Turn {
        if self.act().is_some() {
            self.look(Waited::Moved(moved))
        } else {
            self.move_on(moved)
        }
    }

    /// Asks the screen again, for `wait`.
    fn look(&mut self, waited: Waited) -> Turn {
        let question = match self.lines.front().map(|line| &line.command) {
            Some(Command::Screen(window, Act::Wait { what, .. })) => (*window, what.question()),
            _ => return self.fail(Why::Trouble("nothing was waited for".into())),
        };
        self.doing = Doing::Looking(waited);
        next(Next::Screen(question.0, question.1))
    }

    /// The clock is real: `time +` sleeps once, and `wait` again and again. `slept` is how long it has in all.
    fn sleep(&mut self, slept: Millis) -> Turn {
        let nap = match self.lines.front().map(|line| &line.command) {
            Some(Command::World(WorldCommand::TimeBy { by })) => *by,
            Some(Command::Screen(_, Act::Wait { within, .. })) => {
                let part = Millis(within.0.div_ceil(self.most_looks.max(1).into()));
                part.max(SHORTEST_NAP).min(within.since(slept))
            }
            _ => Millis(0),
        };
        self.doing = Doing::Sleeping(slept.plus(nap));
        next(Next::Sleep(nap))
    }

    fn slept(&mut self, slept: Millis) -> Turn {
        if self.act().is_none() {
            return self.done(Done::Slept(slept));
        }
        self.doing = Doing::Waking(slept);
        next(Next::Quiet)
    }

    fn move_on(&mut self, moved: Moved) -> Turn {
        self.doing = Doing::Moving(Some(moved));
        next(Next::World(WorldCommand::TimeTo { at: moved.target }))
    }

    /// What the screen shows while waiting for something.
    fn looked(&mut self, waited: Waited, done: &ScreenDone) -> Turn {
        let Some(Act::Wait { what, within }) = self.act() else {
            return self.fail(Why::Trouble("nothing was waited for".into()));
        };
        let within = *within;
        let mismatch = match judge(what, done) {
            Ok(Ok(())) => {
                return self.done(Done::After(match waited {
                    Waited::Not => Millis(0),
                    Waited::Moved(moved) => moved.at.since(moved.from),
                    Waited::Slept(slept) => slept,
                }));
            }
            Ok(Err(mismatch)) => mismatch,
            Err(why) => return self.fail(why),
        };
        match waited {
            Waited::Not => {
                self.doing = Doing::Moving(None);
                next(Next::World(WorldCommand::TimeBy { by: within }))
            }
            Waited::Moved(moved) if moved.at < moved.target => self.move_on(moved),
            Waited::Slept(slept) if slept < within => self.sleep(slept),
            Waited::Moved(_) | Waited::Slept(_) => self.fail(Why::Waited(within, mismatch)),
        }
    }

    /// The command has worked.
    fn done(&mut self, done: Done) -> Turn {
        self.doing = Doing::Settling;
        Turn {
            told: self.lines.pop_front().map(|line| Told { line, done }),
            next: Next::Quiet,
        }
    }

    fn fail(&mut self, why: Why) -> Turn {
        let line = self.lines.front().cloned();
        self.end(Err(Failed { line, why }))
    }

    fn end(&mut self, result: Result<(), Failed>) -> Turn {
        self.doing = Doing::Ended(result.clone());
        next(Next::End(result))
    }
}

fn next(next: Next) -> Turn {
    Turn { told: None, next }
}

/// Whether this can be what came of the command.
fn fits_to(command: &Command, done: &Done) -> bool {
    match (command, done) {
        (Command::Log, Done::Logged) => true,
        (Command::World(command), Done::World(done)) => match command {
            WorldCommand::CallFrom { .. } => matches!(done, WorldDone::Calling { .. }),
            WorldCommand::TextFrom { .. } => {
                matches!(
                    done,
                    WorldDone::TextArrived { .. } | WorldDone::TextWaits { .. }
                )
            }
            WorldCommand::OtherSide { .. } => matches!(done, WorldDone::Call { .. }),
            WorldCommand::Battery { .. } | WorldCommand::Charging { .. } => {
                matches!(done, WorldDone::Battery(_))
            }
            WorldCommand::Network(_) => matches!(done, WorldDone::Network(_)),
            WorldCommand::TimeBy { .. }
            | WorldCommand::TimeTo { .. }
            | WorldCommand::TimeSkip { .. } => {
                matches!(done, WorldDone::Time { .. })
            }
            WorldCommand::SetClock(_) => matches!(done, WorldDone::Clock(_)),
            WorldCommand::Device { .. } => matches!(done, WorldDone::Device { .. }),
            WorldCommand::Fault(_) | WorldCommand::NoFaults => matches!(done, WorldDone::Faults(_)),
            WorldCommand::Situation | WorldCommand::Watch => {
                matches!(done, WorldDone::Situation(_))
            }
        },
        (Command::Screen(_, act), Done::Screen(done)) => match act {
            Act::Tree { .. } => matches!(done, ScreenDone::Tree(_)),
            Act::Screenshot { .. } => matches!(done, ScreenDone::Screenshot(_)),
            Act::Tap(_) => matches!(done, ScreenDone::Tapped { .. }),
            Act::Type { .. } => matches!(done, ScreenDone::Typed { .. }),
            Act::Press(_) => matches!(done, ScreenDone::Pressed { .. }),
            // Those are judged, and not only done.
            Act::Expect(_) | Act::Wait { .. } => false,
        },
        _ => false,
    }
}

/// The outer error is for a screen that answers something else.
fn judge(what: &Expect, done: &ScreenDone) -> Result<Result<(), Mismatch>, Why> {
    match (what, done) {
        (Expect::Rules, ScreenDone::Rules(broken)) => Ok(what.judge_rules(broken)),
        (Expect::Rules, other) => Err(other_answer(other)),
        (_, ScreenDone::Tree(tree)) => Ok(what.judge(tree)),
        (_, other) => Err(other_answer(other)),
    }
}

fn other_answer(done: &ScreenDone) -> Why {
    Why::Trouble(format!(
        "the screen should have said how it is, but says \"{done}\""
    ))
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(number) = self.number {
            write!(f, "line {number}: ")?;
        }
        write!(f, "{}", self.command)
    }
}

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.line)?;
        let done = self.done.to_string();
        // What needs several lines comes below.
        let before = if done.contains('\n') { "\n" } else { " -> " };
        write!(f, "{before}{done}")
    }
}

impl fmt::Display for Done {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World(done) => write!(f, "{done}"),
            Self::Screen(done) => write!(f, "{done}"),
            Self::AsExpected => f.write_str("it is so"),
            Self::After(Millis(0)) => f.write_str("it is so already"),
            Self::After(waited) => write!(f, "it is so after {}", Span(*waited)),
            Self::Logged => f.write_str("shown"),
            Self::Program(Deed::Kill) => f.write_str("it is gone, and the others have noticed"),
            Self::Program(Deed::Restart) => f.write_str("it was started"),
            Self::Slept(slept) => write!(f, "{} have passed on the laptop's clock", Span(*slept)),
        }
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = &self.line {
            write!(f, "{line} -> ")?;
        }
        write!(f, "FAILED: {}", self.why)
    }
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World(why) => write!(f, "{why}"),
            Self::Screen(why) => write!(f, "{why}"),
            Self::Mismatch(why) => write!(f, "{why}"),
            Self::Waited(waited, why) => write!(f, "{why}. Waited {}", Span(*waited)),
            Self::Trouble(why) => f.write_str(why),
        }
    }
}
