//! Writes down what is done in an instance.
//!
//! It is connected to the world and the screen like any other program, and counts. So each command of `sim` waits until it is
//! written down, and two things never change their order.
use super::live::{Live, RECORD};
use super::{absolute, outside, process, unwritable};
use device_api::Millis;
use scenario::{Program, Recorder};
use sim_api::{
    ClockMode, ScreenCommand, ScreenDone, ScreenProtocol, Situation, WorldCommand, WorldDone,
    WorldProtocol, WorldReport,
};
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{format, fs, io, println};
use wire::shell::{Event, Hub, Instance, Port, What};
use wire::{Message, MessageOf};

/// How often to look whether it should end.
const LOOK: Duration = Duration::from_millis(50);

enum Any {
    World(MessageOf<WorldProtocol>),
    Screen(MessageOf<ScreenProtocol>),
}

struct Recording {
    path: PathBuf,
    lines: Vec<String>,
    /// There once the world has said how it is.
    recorder: Option<Recorder>,
    /// What the laptop's clock was when the world's was 0. Only if the one follows the other.
    began: Option<Instant>,
    screen: Connection,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Connection {
    NotYet,
    There,
    Lost,
}

pub fn record(live: Live, file: &str) -> Result<(), String> {
    live.all_alive()?;
    let instance = live.instance.clone();
    if process::read_recorder(&instance)?.is_some() {
        let stop = live.how("record --stop");
        return Err(format!(
            "somebody records here already. End that with {stop}"
        ));
    }
    let path = absolute(file);
    // An old one is never replaced: it may be a test that somebody wants to keep.
    let made = fs::File::options().write(true).create_new(true).open(&path);
    made.map_err(|why| match why.kind() {
        io::ErrorKind::AlreadyExists => {
            format!("{} is there already. Take another name", outside(&path))
        }
        _ => unwritable(&path, &why.to_string()),
    })?;
    let result = go_on(&live, &instance, &path);
    if result.is_err() {
        let _ = process::write_recorder(&instance, None);
    }
    result
}

fn go_on(live: &Live, instance: &Instance, path: &Path) -> Result<(), String> {
    let socket = |name: &str, why: io::Error| format!("{name}.sock: {why}");
    let mut hub = Hub::new(RECORD);
    // Only for the question how far this is.
    hub.listen::<WorldProtocol>(&instance.socket(RECORD), Any::World)
        .map_err(|why| socket(RECORD, why))?;
    let world = hub
        .connect::<WorldProtocol>("world", &instance.socket("world"), Any::World)
        .map_err(|why| socket("world", why))?;
    let screen = hub
        .connect::<ScreenProtocol>("screen", &instance.socket("screen"), Any::Screen)
        .map_err(|why| socket("screen", why))?;
    let mut recording = Recording {
        path: path.into(),
        lines: Vec::new(),
        recorder: None,
        began: None,
        screen: Connection::NotYet,
    };
    let me = process::me().map_err(|why| why.to_string())?;
    let (start, mut ready) = (Instant::now(), false);
    loop {
        if let Some(event) = hub.next(Some(LOOK)) {
            recording.take(&mut hub, world, screen, event)?;
        }
        if !ready && recording.recorder.is_some() && recording.screen == Connection::There {
            ready = true;
            process::write_recorder(instance, Some(&me))?;
            let stop = live.how("record --stop");
            println!(
                "recording into {}. End it with Ctrl-C or {stop}",
                outside(path)
            );
        } else if !ready && start.elapsed() > Duration::from_secs(5) {
            return Err("the world or the screen doesn't answer. Both have to run".into());
        }
        // Whoever wants it to end takes the file away.
        if ready && process::read_recorder(instance)? != Some(me) {
            let at = recording.now();
            recording.write(at)?;
            println!("{} is finished", outside(path));
            return Ok(());
        }
    }
}

impl Recording {
    fn take(
        &mut self,
        hub: &mut Hub<Any>,
        world: Port<WorldProtocol>,
        screen: Port<ScreenProtocol>,
        event: Event<Any>,
    ) -> Result<(), String> {
        let from_world = world.is(&event);
        // Somebody who only asks how far this is.
        if !from_world && !screen.is(&event) {
            return Ok(());
        }
        let at = self.now();
        let lines = match (event.what, &mut self.recorder) {
            (What::Opened { .. }, _) => {
                let asked = if from_world {
                    hub.request(world, event.link, WorldCommand::Watch)
                } else {
                    hub.request(screen, event.link, ScreenCommand::Watch)
                };
                asked.map_err(|why| format!("can't watch: {why:?}"))?;
                return Ok(());
            }
            (What::Closed, Some(recorder)) if from_world => recorder.gone(Program::World),
            (What::Closed, Some(recorder)) => {
                self.screen = Connection::Lost;
                recorder.gone(Program::Screen)
            }
            (What::Message(Any::World(Message::Answer { body, .. })), recorder) => {
                let Ok(WorldDone::Situation(now)) = body else {
                    return Err("the world doesn't let itself be watched".into());
                };
                let lines = match recorder {
                    Some(recorder) => recorder.world_back(&now),
                    None => {
                        let (new, lines) = Recorder::new(&now);
                        *recorder = Some(new);
                        lines
                    }
                };
                self.began = began(&now);
                lines
            }
            (What::Message(Any::Screen(Message::Answer { body, .. })), recorder) => {
                if body != Ok(ScreenDone::Watching) {
                    return Err("the screen doesn't let itself be watched".into());
                }
                let before = core::mem::replace(&mut self.screen, Connection::There);
                match recorder {
                    Some(recorder) if before == Connection::Lost => recorder.screen_back(),
                    _ => return Ok(()),
                }
            }
            (What::Message(Any::World(Message::Report { body })), Some(recorder)) => {
                // Somebody may have skipped time. And then whoever taps next must not be before that.
                if at.is_some_and(|at| at < time_of(&body)) {
                    self.began = before(time_of(&body));
                }
                recorder.world(&body)
            }
            (What::Message(Any::Screen(Message::Report { body })), Some(recorder)) => {
                recorder.screen(&body, at)
            }
            _ => return Ok(()),
        };
        self.lines.extend(lines);
        self.write(None)
    }

    /// The time of the world, if it follows the laptop's clock.
    fn now(&self) -> Option<Millis> {
        let passed = self.began?.elapsed().as_millis();
        Some(Millis(u64::try_from(passed).unwrap_or(u64::MAX)))
    }

    /// The whole file anew each time, with what is still open. So it is good at any moment, and Ctrl-C does no harm.
    fn write(&self, at: Option<Millis>) -> Result<(), String> {
        let open = self.recorder.clone().map(|recorder| recorder.finish(at));
        let lines = self.lines.iter().cloned().chain(open.into_iter().flatten());
        let text: String = lines.map(|line| line + "\n").collect();
        fs::write(&self.path, text).map_err(|why| unwritable(&self.path, &why.to_string()))
    }
}

fn began(now: &Situation) -> Option<Instant> {
    match now.mode {
        ClockMode::Real => before(now.at),
        ClockMode::Manual => None,
    }
}

/// So long ago.
fn before(at: Millis) -> Option<Instant> {
    Instant::now().checked_sub(Duration::from_millis(at.0))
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

pub fn stop(live: &mut Live) -> Result<(), String> {
    if process::read_recorder(&live.instance)?.is_none() {
        return Err("nobody records here".into());
    }
    end(&live.instance)?;
    println!("the recording is finished");
    Ok(())
}

/// Lets whoever records here finish, and waits for that.
pub fn end(instance: &Instance) -> Result<(), String> {
    let Some(recorder) = process::read_recorder(instance)? else {
        return Ok(());
    };
    process::write_recorder(instance, None)?;
    process::wait_for_end(&[recorder]).or_else(|_| process::kill([recorder]))
}
