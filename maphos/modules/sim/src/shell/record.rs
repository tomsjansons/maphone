//! Writes down what is done in an instance. What is written when is decided by `scenario`.
//!
//! It is connected to the world and the screen like any other program, and counts. So each command of `sim` waits until it is
//! written down, and two things never change their order.
use super::live::{Live, RECORD};
use super::{absolute, outside, process, unwritable};
use device_api::Millis;
use scenario::{Heard, Program, Recording, ToDo};
use sim_api::{ScreenCommand, ScreenProtocol, WorldCommand, WorldProtocol};
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::{format, fs, io, println};
use wire::shell::{Event, Hub, Instance, Port, What};
use wire::{Message, MessageOf};

/// How often to look whether it should end.
const LOOK: Duration = Duration::from_millis(50);

enum Any {
    World(MessageOf<WorldProtocol>),
    Screen(MessageOf<ScreenProtocol>),
}

pub fn record(mut live: Live, file: &str) -> Result<(), String> {
    live.all_alive()?;
    for program in [Program::World, Program::Screen] {
        if !live.runs(program) {
            let word = program.word();
            let again = live.how(&format!("restart {word}"));
            return Err(format!(
                "without the {word} nothing can be recorded. Start it again with {again}"
            ));
        }
    }
    if process::read_recorder(&live.instance).is_some() {
        return Err(already(&live));
    }
    let mut file = RecordingFile::new(absolute(file))?;
    let result = go_on(&mut live, &mut file);
    if result.is_err() && process::read_recorder(&live.instance) == process::me().ok() {
        let _ = process::write_recorder(&live.instance, None);
    }
    result
}

fn already(live: &Live) -> String {
    let stop = live.how("record --stop");
    format!("somebody records here already. End that with {stop}")
}

fn go_on(live: &mut Live, file: &mut RecordingFile) -> Result<(), String> {
    let socket = |name: &str, why: io::Error| format!("{name}.sock: {why}");
    let instance = live.instance.clone();
    let mut hub = Hub::new(RECORD);
    // Only for the question how far this is.
    hub.listen::<WorldProtocol>(&instance.socket(RECORD), Any::World)
        .map_err(|why| match why.kind() {
            // Another one is just beginning. Nobody else listens there.
            io::ErrorKind::AddrInUse => already(live),
            _ => socket(RECORD, why),
        })?;
    let world = hub
        .connect::<WorldProtocol>("world", &instance.socket("world"), Any::World)
        .map_err(|why| socket("world", why))?;
    let screen = hub
        .connect::<ScreenProtocol>("screen", &instance.socket("screen"), Any::Screen)
        .map_err(|why| socket("screen", why))?;
    let me = process::me().map_err(|why| why.to_string())?;
    let start = Instant::now();
    let now = || Millis(u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX));
    let mut recording = Recording::new();
    let mut told = false;
    loop {
        if let Some(event) = hub.next(Some(LOOK)) {
            let (link, from_world) = (event.link, world.is(&event));
            let todo = match heard(event, world, screen) {
                Some(heard) => recording.step(now(), heard)?,
                None => None,
            };
            match todo {
                Some(ToDo::Watch) if from_world => hub
                    .request(world, link, WorldCommand::Watch)
                    .map(|_| ())
                    .map_err(|why| format!("can't watch: {why:?}"))?,
                Some(ToDo::Watch) => hub
                    .request(screen, link, ScreenCommand::Watch)
                    .map(|_| ())
                    .map_err(|why| format!("can't watch: {why:?}"))?,
                Some(ToDo::Write) if told => file.write(&recording.text(None))?,
                Some(ToDo::Write) | None => {}
            }
        }
        if !told && recording.is_ready() {
            told = true;
            live.alone(|live| {
                live.has_list()?;
                process::write_recorder(&live.instance, Some(&me))
            })?;
            file.write(&recording.text(None))?;
            let stop = live.how("record --stop");
            println!(
                "recording into {}. End it with Ctrl-C or {stop}",
                outside(&file.path)
            );
        } else if !told && start.elapsed() > Duration::from_secs(5) {
            return Err("the world or the screen doesn't answer. Both have to run".into());
        }
        // Whoever wants it to end takes the file away.
        if told && process::read_recorder(&instance) != Some(me) {
            file.write(&recording.text(Some(now())))?;
            println!("{} is finished", outside(&file.path));
            return Ok(());
        }
    }
}

/// `None` if it says nothing about what is done here, such as somebody who only asks how far this is.
fn heard(
    event: Event<Any>,
    world: Port<WorldProtocol>,
    screen: Port<ScreenProtocol>,
) -> Option<Heard> {
    let (from_world, from_screen) = (world.is(&event), screen.is(&event));
    match event.what {
        What::Opened { .. } if from_world => Some(Heard::WorldOpened),
        What::Opened { .. } if from_screen => Some(Heard::ScreenOpened),
        What::Closed if from_world => Some(Heard::WorldClosed),
        What::Closed if from_screen => Some(Heard::ScreenClosed),
        What::Message(Any::World(message)) if from_world => match message {
            Message::Answer { body, .. } => Some(Heard::WorldAnswered(body)),
            Message::Report { body } => Some(Heard::WorldReported(body)),
            Message::Request { .. } => None,
        },
        What::Message(Any::Screen(message)) if from_screen => match message {
            Message::Answer { body, .. } => Some(Heard::ScreenAnswered(body)),
            Message::Report { body } => Some(Heard::ScreenReported(body)),
            Message::Request { .. } => None,
        },
        _ => None,
    }
}

/// Isn't there until there is something to write, and is whole at any moment from then on. So Ctrl-C does no harm, and a recording
/// that can't start leaves nothing.
struct RecordingFile {
    path: PathBuf,
    made: bool,
}

impl RecordingFile {
    /// An old one is never replaced: it may be a test that somebody wants to keep.
    fn new(path: PathBuf) -> Result<Self, String> {
        if fs::symlink_metadata(&path).is_ok() {
            return Err(there_already(&path));
        }
        process::can_write(&path).map_err(|why| unwritable(&path, &why.to_string()))?;
        Ok(Self { path, made: false })
    }

    fn write(&mut self, text: &str) -> Result<(), String> {
        let written = if self.made {
            process::replace(&self.path, text.as_bytes())
        } else {
            process::create(&self.path, text.as_bytes())
        };
        written.map_err(|why| match why.kind() {
            io::ErrorKind::AlreadyExists => there_already(&self.path),
            _ => unwritable(&self.path, &why.to_string()),
        })?;
        self.made = true;
        Ok(())
    }
}

fn there_already(path: &Path) -> String {
    format!("{} is there already. Take another name", outside(path))
}

pub fn stop(live: &mut Live) -> Result<(), String> {
    if process::read_recorder(&live.instance).is_none() {
        return Err("nobody records here".into());
    }
    end(&live.instance)?;
    println!("the recording is finished");
    Ok(())
}

/// Lets whoever records here finish, and waits for that.
pub fn end(instance: &Instance) -> Result<(), String> {
    let Some(recorder) = process::read_recorder(instance) else {
        return Ok(());
    };
    process::write_recorder(instance, None)?;
    process::wait_for_end(&[recorder]).or_else(|_| process::kill([recorder]))
}
