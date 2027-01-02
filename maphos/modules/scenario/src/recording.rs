//! Whoever records: what it hears from the world and the screen, and what it writes in which state.
use crate::{Program, Recorder};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::Millis;
use sim_api::{
    ClockMode, ScreenDone, ScreenProblem, ScreenReport, Situation, WorldDone, WorldProblem,
    WorldReport,
};

/// Something that came over one of its two connections.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // There is one of these at a time, not a list of them.
pub enum Heard {
    /// The world is there, and has not been asked anything yet.
    WorldOpened,
    /// What it answers to `watch`.
    WorldAnswered(Result<WorldDone, WorldProblem>),
    /// It tells something.
    WorldReported(WorldReport),
    /// The connection to it is lost.
    WorldClosed,
    /// The same for the phone's screen.
    ScreenOpened,
    /// What it answers to `watch`.
    ScreenAnswered(Result<ScreenDone, ScreenProblem>),
    /// It tells something.
    ScreenReported(ScreenReport),
    /// The connection to it is lost.
    ScreenClosed,
}

/// What to do after that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToDo {
    /// Send `watch` to whoever has just connected.
    Watch,
    /// Write [`Recording::text`] into the file. Never said before both have answered.
    Write,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Connection {
    #[default]
    NotYet,
    There,
    Lost,
}

/// The state of a recording. `now` is always the laptop's clock, counted from any moment, and never goes back.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    lines: Vec<String>,
    /// There once the world has said how it is.
    recorder: Option<Recorder>,
    /// What the laptop's clock was, and the world's at the same moment. Only if the one follows the other, and the world is there.
    clocks: Option<(Millis, Millis)>,
    world: Connection,
    screen: Connection,
    /// Both have been there.
    ready: bool,
}

impl Recording {
    /// Nobody has said anything yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether both have answered, so that everything from now on is written down.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Takes in one thing. An error means that nothing can be recorded here.
    pub fn step(&mut self, now: Millis, heard: Heard) -> Result<Option<ToDo>, String> {
        let at = self.world_time(now);
        let lines = match heard {
            Heard::WorldOpened | Heard::ScreenOpened => return Ok(Some(ToDo::Watch)),
            Heard::WorldAnswered(answer) => {
                let Ok(WorldDone::Situation(situation)) = answer else {
                    return Err("the world doesn't let itself be watched".into());
                };
                // It was asked only once, so a second answer says nothing.
                if self.world == Connection::There {
                    return Ok(None);
                }
                self.world = Connection::There;
                self.clocks = follows(&situation).then_some((now, situation.at));
                match &mut self.recorder {
                    Some(recorder) => recorder.world_back(&situation),
                    None => {
                        let (recorder, lines) = Recorder::new(&situation);
                        self.recorder = Some(recorder);
                        lines
                    }
                }
            }
            Heard::ScreenAnswered(answer) => {
                if answer != Ok(ScreenDone::Watching) {
                    return Err("the screen doesn't let itself be watched".into());
                }
                let before = core::mem::replace(&mut self.screen, Connection::There);
                match &mut self.recorder {
                    Some(recorder) if before == Connection::Lost => recorder.screen_back(),
                    _ => Vec::new(),
                }
            }
            // Before it has answered nothing was written of it, and after it was lost that was written already.
            Heard::WorldClosed => {
                self.clocks = None;
                self.lost(Program::World)
            }
            Heard::ScreenClosed => self.lost(Program::Screen),
            Heard::WorldReported(report) => match &mut self.recorder {
                Some(recorder) if self.world == Connection::There => {
                    // Somebody may have skipped time. And then whoever taps next must not be before that.
                    let then = time_of(&report);
                    if at.is_some_and(|at| at < then) {
                        self.clocks = Some((now, then));
                    }
                    recorder.world(&report)
                }
                _ => return Ok(None),
            },
            Heard::ScreenReported(report) => match &mut self.recorder {
                Some(recorder) if self.screen == Connection::There => recorder.screen(&report, at),
                _ => return Ok(None),
            },
        };
        self.lines.extend(lines);
        let both = [self.world, self.screen] == [Connection::There; 2];
        self.ready |= both;
        Ok(self.ready.then_some(ToDo::Write))
    }

    fn lost(&mut self, program: Program) -> Vec<String> {
        let connection = match program {
            Program::World => &mut self.world,
            _ => &mut self.screen,
        };
        if *connection != Connection::There {
            return Vec::new();
        }
        let Some(recorder) = &mut self.recorder else {
            // Nothing is written yet, so nobody can come back either.
            *connection = Connection::NotYet;
            return Vec::new();
        };
        *connection = Connection::Lost;
        recorder.gone(program)
    }

    /// The whole file, with what is still open. So it is good at any moment. With `end`, which is the laptop's clock, also the
    /// time that has passed since the last thing.
    pub fn text(&self, end: Option<Millis>) -> String {
        let at = end.and_then(|now| self.world_time(now));
        let open = self.recorder.clone().map(|recorder| recorder.finish(at));
        let open = open.into_iter().flatten();
        let lines = self.lines.iter().cloned().chain(open);
        lines.map(|line| format!("{line}\n")).collect()
    }

    /// The time of the world, if it follows the laptop's clock.
    fn world_time(&self, now: Millis) -> Option<Millis> {
        let (laptop, world) = self.clocks?;
        Some(world.plus(now.since(laptop)))
    }
}

fn follows(situation: &Situation) -> bool {
    situation.mode == ClockMode::Real
}

/// What time it is in the world after this.
fn time_of(report: &WorldReport) -> Millis {
    match report {
        WorldReport::Did {
            done: WorldDone::Time { at, .. },
            ..
        }
        | WorldReport::Did { at, .. } => *at,
        WorldReport::Situation(now) => now.at,
    }
}
