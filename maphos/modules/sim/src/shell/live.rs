//! An instance that runs: its programs, and everything that is asked of them.
use super::process::{self, SOON, alive};
use super::{absolute, outside, unwritable};
use crate::{List, Options, has_noticed, json_or_text, last_lines, log, name, running, sockets};
use scenario::{Deed, Event, Failed, Line, Next, Program, Run, Window};
use sim_api::{
    ScreenCommand, ScreenDone, ScreenProblem, ScreenProtocol, Screenshot, WorldProtocol,
};
use std::collections::BTreeMap;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{format, fs, io, println, thread};
use wire::shell::{CallError, Caller, Instance, Quiet};
use wire::{Counts, Protocol, Running};

/// Everything is quiet by then, or something is wrong.
const LIMIT: Duration = Duration::from_secs(5);
/// The same for starting, as the laptop may have much else to do.
const START: Duration = Duration::from_secs(20);
/// Whoever records is one more program that must have handled everything, or it could write things down in the wrong order.
pub const RECORD: &str = "record";

/// Where the container of this phone waits for its end.
const END: &str = "/tmp/end";

pub struct Live {
    pub instance: Instance,
    list: List,
    /// Whether somebody records.
    recorded: bool,
    callers: BTreeMap<Program, Caller>,
    quiet: Option<Quiet>,
    /// Where pictures go if only a name is given.
    pictures: PathBuf,
    /// How to say something to this instance: what comes before and behind the words.
    call: (&'static str, String),
}

impl Live {
    /// An instance, whether it runs or not.
    pub fn open(folder: PathBuf) -> Result<Self, String> {
        let instance = match Instance::open(&folder) {
            Ok(instance) => instance,
            Err(why) => return Err(unwritable(&folder, &why.to_string())),
        };
        let own = folder.file_name().unwrap_or_default().to_string_lossy();
        let named = if own == "phone" {
            String::new()
        } else {
            format!(" --name {own}")
        };
        Ok(Self {
            list: process::read_list(&instance)?.unwrap_or_default(),
            recorded: process::read_recorder(&instance)?.is_some(),
            instance,
            callers: BTreeMap::new(),
            quiet: None,
            pictures: absolute(""),
            call: ("maphos/sim ", named),
        })
    }

    /// One for a scenario. It can't be spoken to from outside.
    pub fn for_scenario(folder: PathBuf, pictures: PathBuf) -> Result<Self, String> {
        let live = Self::open(folder)?;
        let call = ("the line: ", String::new());
        Ok(Self {
            pictures,
            call,
            ..live
        })
    }

    /// An instance that was started. Programs may have ended since.
    pub fn started(folder: PathBuf) -> Result<Self, String> {
        let live = Self::open(folder)?;
        if process::read_list(&live.instance)?.is_none() {
            let start = live.how("start --headless");
            return Err(format!("nothing runs here. Start it with {start}"));
        }
        Ok(live)
    }

    /// What somebody has to write to get this done.
    pub fn how(&self, words: &str) -> String {
        format!("{}{words}{}", self.call.0, self.call.1)
    }

    pub fn start(&mut self, options: &Options) -> Result<(), String> {
        if self
            .list
            .programs()
            .iter()
            .any(|(_, process)| alive(*process))
        {
            let stop = self.how("stop");
            return Err(format!("this phone runs already. End it with {stop}"));
        }
        // What is left from the last time would only confuse.
        for program in Program::ALL {
            let _ = fs::remove_file(self.instance.log(name(program)));
            let _ = fs::remove_file(process::printed(&self.instance, program));
        }
        self.write_contacts()?;
        self.list = List {
            options: options.clone(),
            running: BTreeMap::new(),
        };
        self.recorded = false;
        let started = Program::ALL
            .into_iter()
            .try_for_each(|program| self.spawn(program))
            .and_then(|()| self.wait_for_quiet(START));
        if let Err(why) = started {
            self.end()?;
            return Err(why);
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        if self.list.running.is_empty() && !self.recorded {
            println!("nothing was running");
            return self.end();
        }
        if let Err(why) = self.all_alive() {
            println!("{why}");
        }
        self.end()?;
        println!("stopped. The phone's data is still there");
        Ok(())
    }

    /// Somebody has closed the window of this program, which is the one that runs this. Without its screen the phone is of no use, so
    /// everything ends. Without the controls it goes on, as if they had been killed by command.
    pub fn closed(&mut self, program: Program) -> Result<(), String> {
        println!("the window was closed");
        if program == Program::Screen {
            self.end()?;
            return end_container();
        }
        self.list.set(program, None);
        process::write_list(&self.instance, Some(&self.list))
    }

    /// Ends everything that belongs to this instance, but not whoever does this.
    pub fn end(&mut self) -> Result<(), String> {
        super::record::end(&self.instance)?;
        let all = self.list.programs().into_iter();
        let all = all.map(|(_, process)| process);
        let others = all.filter(|process| process.pid != std::process::id());
        process::kill(others.collect::<Vec<_>>())?;
        self.list = List::default();
        self.forget();
        process::write_list(&self.instance, None)
    }

    pub fn reset(&mut self) -> Result<(), String> {
        let runs = self.list.running.contains_key(name(Program::Phone));
        // It remembers everything while it runs.
        if runs {
            self.kill(Program::Phone)?;
        }
        let data = self.instance.data();
        match fs::remove_dir_all(&data) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => {
                return Err(unwritable(&data, &why.to_string()));
            }
            _ => {}
        }
        self.write_contacts()?;
        if runs {
            self.spawn(Program::Phone)?;
            self.wait_for_quiet(LIMIT)?;
        }
        println!("the phone has forgotten everything but its contacts");
        Ok(())
    }

    /// The people of the world, where the phone reads them when it starts.
    fn write_contacts(&self) -> Result<(), String> {
        let path = self.instance.data().join("contacts.json");
        let people = serde_json::to_vec_pretty(&world::people()).map_err(io::Error::other);
        let written = fs::create_dir_all(self.instance.data()).and(people);
        let written = written.and_then(|people| fs::write(&path, people));
        written.map_err(|why| unwritable(&path, &why.to_string()))
    }

    fn spawn(&mut self, program: Program) -> Result<(), String> {
        let process = process::spawn(&self.instance, program, &self.list.options);
        let process = process.map_err(|why| format!("can't start {}: {why}", program.word()))?;
        self.list.set(program, Some(process));
        self.forget();
        process::write_list(&self.instance, Some(&self.list))
    }

    /// The others notice it only a moment later. Until then the screen would show what was before.
    fn kill(&mut self, program: Program) -> Result<(), String> {
        let killed = self.list.programs().into_iter();
        let killed: Vec<_> = killed.filter(|(one, _)| *one == program).collect();
        process::kill(killed.into_iter().map(|(_, process)| process))?;
        self.list.set(program, None);
        self.forget();
        process::write_list(&self.instance, Some(&self.list))?;
        let end = Instant::now() + LIMIT;
        let mut others: Vec<_> = self
            .should_run()
            .into_iter()
            .map(|(_, path)| (path, None))
            .collect();
        loop {
            let counts: Vec<Counts> = others
                .iter_mut()
                .filter_map(|(path, caller)| counts(path, caller))
                .collect();
            if has_noticed(program, &counts) {
                return Ok(());
            }
            if Instant::now() > end {
                let program = program.word();
                return Err(format!(
                    "{program} was killed, but the others don't notice it"
                ));
            }
            thread::sleep(SOON);
        }
    }

    /// Connections are only good for the programs they were made with.
    fn forget(&mut self) {
        self.callers.clear();
        self.quiet = None;
    }

    /// Who should run now, and where to ask.
    fn should_run(&self) -> Vec<(Running, PathBuf)> {
        let programs = self.list.programs().into_iter();
        let mut all: Vec<_> = programs
            .map(|(program, _)| (running(program), self.socket(program)))
            .collect();
        if self.recorded {
            let recorder = Running::new(RECORD, &[RECORD]);
            all.push((recorder, self.instance.socket(RECORD)));
        }
        all
    }

    fn socket(&self, program: Program) -> PathBuf {
        let own = sockets(program).last().copied();
        self.instance.socket(own.unwrap_or_default())
    }

    /// The error says which programs have ended by themselves, and how.
    pub fn all_alive(&self) -> Result<(), String> {
        let mut dead = String::new();
        for (program, process) in self.list.programs() {
            if alive(process) {
                continue;
            }
            let word = program.word();
            let printed = process::printed(&self.instance, program);
            let logged = self.instance.log(name(program));
            dead.push_str(&format!("{word} has ended by itself."));
            for (what, path) in [("It printed", printed), ("The end of its log", logged)] {
                let text = fs::read(&path).unwrap_or_default();
                let text = last_lines(&String::from_utf8_lossy(&text), 8);
                if !text.is_empty() {
                    dead.push_str(&format!("\n{what}, {}:{text}", outside(&path)));
                }
            }
            let again = self.how(&format!("restart {word}"));
            dead.push_str(&format!("\nStart it again with {again}\n"));
        }
        if dead.is_empty() {
            Ok(())
        } else {
            Err(dead.trim_end().into())
        }
    }

    fn wait_for_quiet(&mut self, limit: Duration) -> Result<(), String> {
        let end = Instant::now() + limit;
        loop {
            self.all_alive()?;
            if self.quiet.is_none() {
                self.quiet = Some(Quiet::new("sim", self.should_run()));
            }
            // In parts, so that a program that ends in the meantime is noticed soon.
            let quiet = self
                .quiet
                .as_mut()
                .map(|quiet| quiet.wait(Duration::from_secs(1)));
            let Some(Err(busy)) = quiet else {
                return Ok(());
            };
            if Instant::now() >= end {
                self.all_alive()?;
                let busy: Vec<String> = busy.iter().map(ToString::to_string).collect();
                let (secs, busy) = (limit.as_secs(), busy.join(", "));
                let log = self.how("log");
                return Err(format!(
                    "not quiet after {secs} s: {busy}. What it does: {log}"
                ));
            }
        }
    }

    fn ask<P: Protocol>(
        &mut self,
        program: Program,
        body: P::Request,
    ) -> Result<P::Answer, String> {
        let word = program.word();
        if !self.list.running.contains_key(name(program)) {
            let again = self.how(&format!("restart {word}"));
            return Err(format!(
                "{word} was killed or closed before. Start it again with {again}"
            ));
        }
        let asked = match self.callers.remove(&program) {
            Some(caller) => Ok(caller),
            None => Caller::connect("sim", &self.socket(program), LIMIT),
        };
        let answer = asked.and_then(|mut caller| {
            let answer = caller.ask::<P>(body, LIMIT)?;
            self.callers.insert(program, caller);
            Ok(answer)
        });
        answer.map_err(|why: CallError| match self.all_alive() {
            Err(dead) => dead,
            Ok(()) => format!("{word} doesn't answer: {why}"),
        })
    }

    /// The tree or the picture go to whoever asked, and files have names there too.
    pub fn screen(
        &mut self,
        window: Window,
        command: ScreenCommand,
    ) -> Result<Result<ScreenDone, ScreenProblem>, String> {
        let program = match window {
            Window::Phone => Program::Screen,
            Window::Controls => Program::Controls,
        };
        let ScreenCommand::Screenshot { file } = command else {
            return self.ask::<ScreenProtocol>(program, command);
        };
        let path = self.pictures.join(file);
        if path.starts_with(&self.pictures) {
            let _ = fs::create_dir_all(&self.pictures);
        }
        let file = path.display().to_string();
        let done = self.ask::<ScreenProtocol>(program, ScreenCommand::Screenshot { file })?;
        match done {
            Ok(ScreenDone::Screenshot(done)) => Ok(Ok(ScreenDone::Screenshot(Screenshot {
                file: outside(&path),
                ..done
            }))),
            Err(ScreenProblem::Write { why, .. }) => Err(unwritable(&path, &why)),
            other => Ok(other),
        }
    }

    /// Everything that was written so far, in its order, and what the programs have printed.
    pub fn log(&self) -> String {
        let read = |path: PathBuf| {
            let text = fs::read(path).unwrap_or_default();
            String::from_utf8_lossy(&text).into_owned()
        };
        let all = Program::ALL.map(|program| read(self.instance.log(name(program))));
        let mut text = log(all.iter().map(String::as_str));
        for program in Program::ALL {
            let printed = read(process::printed(&self.instance, program));
            if !printed.is_empty() {
                text.push_str(&format!("{} has printed:\n{printed}", program.word()));
            }
        }
        text
    }

    /// Does all of these, and hands over what is to be printed.
    pub fn run(
        &mut self,
        lines: impl IntoIterator<Item = Line>,
        say: &mut dyn FnMut(String),
    ) -> Result<(), String> {
        let mut run = Run::new(lines);
        let mut event = Event::Begin;
        loop {
            let turn = run.step(event);
            // The log itself was shown already.
            if let Some(told) = turn.told.filter(|told| told.done != scenario::Done::Logged) {
                say(json_or_text(&told));
            }
            let came = match turn.next {
                Next::End(result) => return result.map_err(|failed: Failed| failed.to_string()),
                Next::Quiet => self.wait_for_quiet(LIMIT).map(|()| Event::Quiet),
                Next::World(command) => self
                    .ask::<WorldProtocol>(Program::World, command)
                    .map(Event::World),
                Next::Screen(window, command) => self.screen(window, command).map(Event::Screen),
                Next::Log => {
                    say(self.log().trim_end().into());
                    Ok(Event::Logged)
                }
                Next::Program(deed, program) => {
                    let killed = self.kill(program);
                    let done = match deed {
                        Deed::Kill => killed,
                        Deed::Restart => killed.and_then(|()| self.spawn(program)),
                    };
                    done.map(|()| Event::Program)
                }
                Next::Sleep(nap) => {
                    thread::sleep(Duration::from_millis(nap.0));
                    Ok(Event::Slept)
                }
            };
            event = came.unwrap_or_else(Event::Trouble);
        }
    }
}

/// What a program has sent and handled. `None` if it doesn't say, as then it has no connections either.
fn counts(path: &Path, caller: &mut Option<Caller>) -> Option<Counts> {
    if caller.is_none() {
        *caller = Caller::connect("sim", path, Duration::ZERO).ok();
    }
    let counts = caller.as_mut()?.counts(LIMIT).ok();
    if counts.is_none() {
        *caller = None;
    }
    counts
}

/// In its container, `maphos/sim` waits for a line from here, and then the container ends. Elsewhere there is nothing to end.
fn end_container() -> Result<(), String> {
    let waits = fs::metadata(END).is_ok_and(|end| end.file_type().is_fifo());
    if !waits {
        return Ok(());
    }
    fs::write(END, "\n").map_err(|why| unwritable(Path::new(END), &why.to_string()))
}
