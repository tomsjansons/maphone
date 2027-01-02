//! An instance that runs: its programs, and everything that is asked of them.
use super::process::{self, SOON, alive};
use super::{absolute, outside, unwritable};
use crate::{
    List, Options, Process, has_noticed, json_or_text, last_lines, log, name, running, sockets,
};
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
/// How long to wait for quiet before looking at the list again.
const PART: Duration = Duration::from_secs(1);
/// Whoever records is one more program that must have handled everything, or it could write things down in the wrong order.
pub const RECORD: &str = "record";

/// Where the container of this phone waits for its end.
const END: &str = "/tmp/end";

pub struct Live {
    pub instance: Instance,
    /// As it was read last. Somebody else may have changed it since.
    list: List,
    /// Whether there is one.
    started: bool,
    /// Why it can't be read. Then `list` has what was found running.
    broken: Option<String>,
    /// Whoever records.
    recorder: Option<Process>,
    /// Nobody else can change the list now.
    locked: bool,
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
        let mut live = Self {
            list: List::default(),
            started: false,
            broken: None,
            recorder: None,
            locked: false,
            instance,
            callers: BTreeMap::new(),
            quiet: None,
            pictures: absolute(""),
            call: call(&folder),
        };
        live.reload();
        Ok(live)
    }

    /// Reads again who should run.
    fn reload(&mut self) {
        let list = process::read_list(&self.instance);
        let recorder = process::read_recorder(&self.instance);
        self.started = !matches!(list, Ok(None));
        let (list, broken) = match list {
            Ok(list) => (list.unwrap_or_default(), None),
            Err(why) => {
                let mut found = List::default();
                for (program, process) in process::find(&self.instance) {
                    found.set(program, Some(process));
                }
                (found, Some(why))
            }
        };
        self.broken = broken;
        if (&self.list, self.recorder) != (&list, recorder) {
            (self.list, self.recorder) = (list, recorder);
            self.forget();
        }
    }

    /// Does this while nobody else can change what runs here, and with the list as it is then.
    pub fn alone<T>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.locked {
            return change(self);
        }
        let lock = process::lock(&self.instance)?;
        self.locked = true;
        self.reload();
        let done = change(self);
        self.locked = false;
        drop(lock);
        done
    }

    /// Writes down who should run.
    fn save(&self) -> Result<(), String> {
        process::write_list(&self.instance, self.started.then_some(&self.list))
    }

    /// An error if nothing was started here, or if nobody can say what.
    pub fn has_list(&self) -> Result<(), String> {
        if let Some(why) = &self.broken {
            let (stop, start) = (self.how("stop"), self.how("start --headless"));
            return Err(format!("{why}. End what runs with {stop}, then {start}"));
        }
        if !self.started {
            return Err("it was stopped in the meantime".into());
        }
        Ok(())
    }

    /// Whether it should run, and wasn't killed by command.
    pub fn runs(&self, program: Program) -> bool {
        self.list.running.contains_key(name(program))
    }

    fn any_alive(&self) -> bool {
        let mut programs = self.list.programs().into_iter();
        programs.any(|(_, process)| alive(process))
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
        let nothing = |how: String| Err(format!("nothing runs here. Start it with {how}"));
        // A name that was never used leaves no folder behind.
        if !folder.exists() {
            let (before, behind) = call(&folder);
            return nothing(format!("{before}start --headless{behind}"));
        }
        let live = Self::open(folder)?;
        // All of them are gone if the laptop was turned off.
        let gone = !live.list.running.is_empty() && !live.any_alive();
        if live.broken.is_none() && (!live.started || gone) {
            return nothing(live.how("start --headless"));
        }
        live.has_list()?;
        Ok(live)
    }

    /// What somebody has to write to get this done.
    pub fn how(&self, words: &str) -> String {
        format!("{}{words}{}", self.call.0, self.call.1)
    }

    pub fn start(&mut self, options: &Options) -> Result<(), String> {
        self.alone(|live| {
            if live.any_alive() {
                let stop = live.how("stop");
                return Err(format!("this phone runs already. End it with {stop}"));
            }
            // What is left from the last time would only confuse.
            for program in Program::ALL {
                let _ = fs::remove_file(live.instance.log(name(program)));
                let _ = fs::remove_file(process::printed(&live.instance, program));
            }
            live.write_contacts()?;
            (live.started, live.broken) = (true, None);
            live.list = List {
                options: options.clone(),
                running: BTreeMap::new(),
            };
            let mut all = Program::ALL.into_iter();
            all.try_for_each(|program| live.spawn(program))
                .map_err(|why| live.give_up(why))
        })?;
        // Not alone any more, so that somebody can close a window or stop it.
        self.wait_for_quiet(START).map_err(|why| self.give_up(why))
    }

    /// It didn't start, for this reason. So nothing of it stays.
    fn give_up(&mut self, why: String) -> String {
        match self.alone(Self::end) {
            Ok(()) => why,
            Err(also) => format!("{why}\nAnd what was started could not be ended: {also}"),
        }
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.alone(|live| {
            if !live.any_alive() && live.recorder.is_none() {
                println!("nothing was running");
                return live.end();
            }
            if let Err(why) = live.all_alive() {
                println!("{why}");
            }
            live.end()?;
            println!("stopped. The phone's data is still there");
            Ok(())
        })
    }

    /// Somebody has closed the window of this program, which is the one that runs this. Without its screen the phone is of no use, so
    /// everything ends. Without the controls it goes on, as if they had been killed by command.
    pub fn closed(&mut self, program: Program) -> Result<(), String> {
        println!("the window was closed");
        let all = self.alone(|live| {
            // Somebody may have started another one in place of this one just now.
            let me = (program, std::process::id());
            let mut listed = live.list.programs().into_iter();
            if !listed.any(|(program, process)| (program, process.pid) == me) {
                return Ok(false);
            }
            if program == Program::Screen {
                return live.end().map(|()| true);
            }
            live.has_list()?;
            live.list.set(program, None);
            live.save().map(|()| false)
        })?;
        if all { end_container() } else { Ok(()) }
    }

    /// Ends everything that belongs to this instance, but not whoever does this.
    pub fn end(&mut self) -> Result<(), String> {
        super::record::end(&self.instance)?;
        let all = self.list.programs().into_iter();
        let all = all.map(|(_, process)| process);
        let others = all.filter(|process| process.pid != std::process::id());
        process::kill(others.collect::<Vec<_>>())?;
        self.list = List::default();
        self.started = false;
        self.forget();
        self.save()
    }

    pub fn reset(&mut self) -> Result<(), String> {
        let runs = self.alone(|live| {
            let runs = live.any_alive();
            if runs {
                live.has_list()?;
            }
            let runs = runs && live.runs(Program::Phone);
            // It remembers everything while it runs.
            if runs {
                live.kill(Program::Phone)?;
            }
            let data = live.instance.data();
            match fs::remove_dir_all(&data) {
                Err(why) if why.kind() != io::ErrorKind::NotFound => {
                    return Err(unwritable(&data, &why.to_string()));
                }
                _ => {}
            }
            live.write_contacts()?;
            if runs {
                live.spawn(Program::Phone)?;
            }
            Ok(runs)
        })?;
        if runs {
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
        self.save().map_err(|why| {
            // Nobody may run who isn't on the list, such as when the disk is full.
            self.list.set(program, None);
            match process::kill([process]) {
                Ok(()) => why,
                Err(also) => format!("{why}\nAnd {} can't be ended: {also}", program.word()),
            }
        })
    }

    /// Kills or restarts one of them. The list is read again first, as somebody else may have changed it.
    fn change(&mut self, deed: Deed, program: Program) -> Result<(), String> {
        self.alone(|live| {
            live.has_list()?;
            live.kill(program)?;
            match deed {
                Deed::Kill => Ok(()),
                Deed::Restart => live.spawn(program),
            }
        })
    }

    /// The others notice it only a moment later. Until then the screen would show what was before.
    fn kill(&mut self, program: Program) -> Result<(), String> {
        let killed = self.list.programs().into_iter();
        let killed = killed.filter(|(one, _)| *one == program);
        let killed: Vec<Process> = killed.map(|(_, process)| process).collect();
        if !killed.is_empty() {
            process::kill(killed)?;
            self.list.set(program, None);
            self.forget();
            self.save()?;
        }
        let end = Instant::now() + LIMIT;
        let mut others: Vec<_> = self
            .should_run()
            .into_iter()
            .map(|(_, path, process)| (path, process, None))
            .collect();
        loop {
            // One that has ended by itself has no connections either.
            let counts: Vec<Option<Counts>> = others
                .iter_mut()
                .filter(|(_, process, _)| alive(*process))
                .map(|(path, _, caller)| counts(path, caller))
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
    fn should_run(&self) -> Vec<(Running, PathBuf, Process)> {
        let programs = self.list.programs().into_iter();
        let mut all: Vec<_> = programs
            .map(|(program, process)| (running(program), self.socket(program), process))
            .collect();
        if let Some(process) = self.recorder {
            let recorder = Running::new(RECORD, &[RECORD]);
            all.push((recorder, self.instance.socket(RECORD), process));
        }
        all
    }

    fn socket(&self, program: Program) -> PathBuf {
        let own = sockets(program).last().copied();
        self.instance.socket(own.unwrap_or_default())
    }

    /// The error says which programs have ended by themselves, and how.
    pub fn all_alive(&mut self) -> Result<(), String> {
        let programs = self.list.programs();
        if programs.iter().all(|(_, process)| alive(*process)) {
            return Ok(());
        }
        // Another command may be restarting it at this moment. When it is done, the list says what is true.
        self.alone(|live| live.say_who_died())
    }

    fn say_who_died(&self) -> Result<(), String> {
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
            self.reload();
            self.has_list()?;
            self.all_alive()?;
            if self.quiet.is_none() {
                let all = self.should_run().into_iter();
                let all = all.map(|(program, path, _)| (program, path));
                self.quiet = Some(Quiet::new("sim", all));
            }
            // In parts, so that it is noticed soon when a program ends, or somebody else has changed the list.
            let quiet = self.quiet.as_mut().map(|quiet| quiet.wait(PART));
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
        if !self.runs(program) {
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
                Next::Program(deed, program) => self.change(deed, program).map(|()| Event::Program),
                Next::Sleep(nap) => {
                    thread::sleep(Duration::from_millis(nap.0));
                    Ok(Event::Slept)
                }
            };
            event = came.unwrap_or_else(Event::Trouble);
        }
    }
}

/// What to write on the laptop before and behind the words, for the instance in this folder.
fn call(folder: &Path) -> (&'static str, String) {
    let own = folder.file_name().unwrap_or_default().to_string_lossy();
    let named = if own == "phone" {
        String::new()
    } else {
        format!(" --name {own}")
    };
    ("maphos/sim ", named)
}

/// What a program has sent and handled. `None` if it doesn't say.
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
