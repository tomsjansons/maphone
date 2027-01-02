//! What somebody does, as the lines of a scenario.
use crate::command::{Act, Command, Deed, Program, Window};
use crate::words::Plain;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::Millis;
use sim_api::{
    ClockMode, Coverage, Live, ScreenReport, SetClock, Situation, Target, WorldCommand, WorldDone,
    WorldReport,
};

/// Turns the reports to a watcher into lines. Time that passed in between becomes a line too, also when the laptop's clock moved
/// it. So what was clicked with the real clock can be played with one that is moved by hand.
#[derive(Clone, Debug)]
pub struct Recorder {
    /// Up to here the lines have come.
    written: Millis,
    /// And up to here the world.
    at: Millis,
    /// Typed, and perhaps there is more to come. Keys arrive one by one.
    typed: String,
    /// How many phones the world has last told of, and whether the phone was seen to go.
    phones: u32,
    phone_gone: bool,
}

impl Recorder {
    /// Begins with how the world is, as in the answer to `watch`. The lines bring a new world to the same state, as far as that
    /// can be done. What can't be is a comment.
    pub fn new(now: &Situation) -> (Self, Vec<String>) {
        let mut commands = Vec::from([
            WorldCommand::Battery {
                level: now.battery.level,
            },
            WorldCommand::Charging {
                on: now.battery.charging,
            },
            WorldCommand::Network(Coverage::Exactly(now.network)),
            WorldCommand::SetClock(SetClock::Exactly(now.clock)),
        ]);
        commands.extend(now.missing.iter().map(|device| WorldCommand::Device {
            device: *device,
            here: false,
        }));
        commands.extend(now.faults.iter().copied().map(WorldCommand::Fault));
        let mut lines = Vec::from(["# How it was at the beginning:".to_string()]);
        lines.extend(
            commands
                .into_iter()
                .map(|one| Command::World(one).to_string()),
        );
        for Live { with, .. } in &now.calls {
            lines.push(format!(
                "# There was a call with {} already. It isn't in here.",
                Plain(with)
            ));
        }
        if now.texts_waiting > 0 {
            lines.push("# There were texts on their way. They aren't in here.".into());
        }
        if now.mode == ClockMode::Real {
            lines.push("# Recorded with the real clock, so times are odd.".into());
        }
        lines.push("# What happened:".into());
        let recorder = Self {
            written: now.at,
            at: now.at,
            typed: String::new(),
            phones: now.phones,
            phone_gone: false,
        };
        (recorder, lines)
    }

    /// Something from the world.
    pub fn world(&mut self, report: &WorldReport) -> Vec<String> {
        let mut lines = Vec::new();
        let (at, command, done) = match report {
            WorldReport::Did { at, command, done } => (at, command, done),
            // It follows from what was done, or from time passing, and that comes by itself when it is played. But for the phone.
            WorldReport::Situation(now) => {
                let before = core::mem::replace(&mut self.phones, now.phones);
                if before > 0 && now.phones == 0 {
                    self.phone_gone = true;
                    return self.program(Deed::Kill, Program::Phone);
                }
                if now.phones > 0 && core::mem::take(&mut self.phone_gone) {
                    return self.program(Deed::Restart, Program::Phone);
                }
                return lines;
            }
        };
        self.write_typed(&mut lines);
        self.at = self.at.max(*at);
        if let (WorldCommand::TimeSkip { by }, WorldDone::Time { at, .. }) = (command, done) {
            // Not a wait: the phone hears of everything in it only at the end, and may do something else then.
            self.write_time(&mut lines);
            lines.push(Command::World(command.clone()).to_string());
            self.written = self.written.plus(*by);
            self.at = self.at.max(*at);
            return lines;
        }
        if let WorldDone::Time { at, target, .. } = done {
            self.at = self.at.max(*at);
            // Several moves with the same target are one wait. If something else comes in between, the wait is cut there.
            if at == target {
                self.write_time(&mut lines);
            }
            return lines;
        }
        if !command.changes_something() {
            return lines;
        }
        self.write_time(&mut lines);
        lines.push(Command::World(command.clone()).to_string());
        lines
    }

    /// Something from the phone's screen. Not from the controls: what is clicked there comes from the world.
    ///
    /// A screen doesn't know the time of the world. `at` is that, if somebody has asked. It only matters with the real clock.
    pub fn screen(&mut self, report: &ScreenReport, at: Option<Millis>) -> Vec<String> {
        let mut lines = Vec::new();
        match report {
            ScreenReport::Typed { text } => {
                if self.typed.is_empty() {
                    self.at = self.at.max(at.unwrap_or(self.at));
                    self.write_time(&mut lines);
                }
                self.typed.push_str(text);
            }
            ScreenReport::Pressed(key) => {
                self.begin_act(&mut lines, at);
                lines.push(Command::Screen(Window::Phone, Act::Press(*key)).to_string());
            }
            ScreenReport::Tapped(target) => {
                self.begin_act(&mut lines, at);
                if matches!(target, Target::Label(label) | Target::WithRole { label, .. } if label.is_empty())
                {
                    lines.push(
                        "# Something without a label was tapped here. The screen didn't say where, so it isn't in here."
                            .into(),
                    );
                    return lines;
                }
                let tap = Command::Screen(Window::Phone, Act::Tap(target.clone()));
                lines.push(tap.to_string());
            }
        }
        lines
    }

    /// The connection to the world or the screen was lost, so somebody has killed it. Nobody has to say that of the phone, as the
    /// world does.
    pub fn gone(&mut self, program: Program) -> Vec<String> {
        self.program(Deed::Kill, program)
    }

    /// The screen is there again.
    pub fn screen_back(&mut self) -> Vec<String> {
        self.program(Deed::Restart, Program::Screen)
    }

    /// The world is there again, with what it answers to `watch`. Its time has begun anew.
    pub fn world_back(&mut self, now: &Situation) -> Vec<String> {
        let mut lines = self.program(Deed::Restart, Program::World);
        if now.phones > 0 && core::mem::take(&mut self.phone_gone) {
            lines.extend(self.program(Deed::Restart, Program::Phone));
        }
        (self.written, self.at) = (now.at, now.at);
        self.phones = now.phones;
        lines
    }

    fn program(&mut self, deed: Deed, program: Program) -> Vec<String> {
        let mut lines = Vec::new();
        self.begin_act(&mut lines, None);
        lines.push(Command::Program(deed, program).to_string());
        lines
    }

    /// The last lines. With `at`, also the time that has passed since.
    pub fn finish(mut self, at: Option<Millis>) -> Vec<String> {
        let mut lines = Vec::new();
        self.write_typed(&mut lines);
        self.at = self.at.max(at.unwrap_or(self.at));
        self.write_time(&mut lines);
        lines
    }

    /// What was done before this comes first, and then the time up to it.
    fn begin_act(&mut self, lines: &mut Vec<String>, at: Option<Millis>) {
        self.write_typed(lines);
        self.at = self.at.max(at.unwrap_or(self.at));
        self.write_time(lines);
    }

    fn write_typed(&mut self, lines: &mut Vec<String>) {
        if !self.typed.is_empty() {
            let text = core::mem::take(&mut self.typed);
            lines.push(Command::Screen(Window::Phone, Act::Type { text }).to_string());
        }
    }

    fn write_time(&mut self, lines: &mut Vec<String>) {
        if self.at > self.written {
            let by = self.at.since(self.written);
            self.written = self.at;
            lines.push(Command::World(WorldCommand::TimeBy { by }).to_string());
        }
    }
}
