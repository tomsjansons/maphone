//! An app with its screen: takes events, commands and fingers, and says what comes of them.
use crate::{App, Event, EventOf, RequestOf};
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{
    Role, ScreenCommand, ScreenDone, ScreenProblem, ScreenReport, Screenshot, Target, Tree,
};
use ui::{Frame, Input, Key, Picture, Screen, Ui};
use wire::{Line, encode};

/// What comes of something that was done to the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<Q> {
    /// To ask the other program.
    pub requests: Vec<Q>,
    /// To tell everybody who watches.
    pub report: Option<ScreenReport>,
}

/// The reply to a command.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // There is one of these at a time.
pub enum Reply {
    /// Say this.
    Say(Result<ScreenDone, ScreenProblem>),
    /// Write this file, and then say that it was written, or why not.
    Write {
        /// The bytes of the file.
        png: Vec<u8>,
        /// What to say if it worked.
        done: Screenshot,
    },
}

/// An [`App`] with its screen.
#[derive(Debug)]
pub struct Program<A: App> {
    app: A,
    ui: Ui,
    screen: Screen,
    frame: Frame<A::Action>,
    revision: u64,
    /// Whether a finger of the window is down. A mouse that only passes over the screen changes nothing.
    down: bool,
}

impl<A: App> Program<A> {
    /// Shows the app for the first time. `ui` may have been used before, for example by another program in a test.
    pub fn new(mut ui: Ui, app: A, screen: Screen) -> Self {
        ui.forget();
        let screen = Screen {
            on: app.is_on(),
            ..screen
        };
        let frame = ui.show(&screen, app.view());
        Self {
            app,
            ui,
            screen,
            frame,
            revision: 0,
            down: false,
        }
    }

    /// The app itself.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// What is on the screen now.
    pub fn frame(&self) -> &Frame<A::Action> {
        &self.frame
    }

    /// Grows whenever the screen may look different. So a window knows whether it needs a new picture.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The pixels. Nothing is drawn until somebody asks.
    pub fn picture(&mut self) -> Picture {
        self.ui.draw(&self.frame)
    }

    /// Gives back the [`Ui`], as reading its font takes long.
    pub fn into_ui(self) -> Ui {
        self.ui
    }

    /// The window has another size now, and the app fills it.
    pub fn resize(&mut self, width: u32, height: u32, scale: u32) {
        let sides = |n: u32| n.clamp(1, Screen::LARGEST);
        self.screen.width = sides(width);
        self.screen.height = sides(height);
        self.screen.scale = scale.clamp(25, 1000);
        self.show();
    }

    /// Something happened elsewhere.
    pub fn step(&mut self, event: EventOf<A>) -> Vec<RequestOf<A>> {
        let requests = self.app.step(event);
        self.show();
        requests
    }

    /// A finger, the wheel, text or a key of a window. A finger that is lifted outside the screen taps nothing.
    pub fn input(&mut self, input: Input) -> Outcome<RequestOf<A>> {
        let input = match input {
            Input::Down { x, y } | Input::Up { x, y } if !self.has(x, y) => Input::Cancel,
            input => input,
        };
        let report = match &input {
            // It does nothing, and as a command it would be an error.
            Input::Up { .. } | Input::Text(_) if self.nothing_to_tap().is_some() => None,
            Input::Up { x, y } => {
                let tap = self.ui.would_tap(&self.frame, *x, *y);
                tap.map(|on| {
                    let tree = on.map(|_| self.frame.tree(false));
                    let nodes = tree.iter().flat_map(Tree::nodes);
                    let mut labels = nodes.filter(|(_, node)| Some(node.id) == on);
                    let label = labels.next().map(|(_, node)| node.label.as_str());
                    ScreenReport::Tapped(self.best_target(label, *x, *y))
                })
            }
            Input::Text(text) => {
                let typed = self.ui.type_text(&self.frame, text);
                typed
                    .is_ok()
                    .then(|| ScreenReport::Typed { text: text.clone() })
            }
            Input::Key(key) => Some(ScreenReport::Pressed(named(*key))),
            _ => None,
        };
        match input {
            Input::Down { .. } => self.down = true,
            Input::Up { .. } | Input::Cancel => self.down = false,
            Input::Move { .. } if !self.down => {
                return Outcome {
                    requests: Vec::new(),
                    report,
                };
            }
            _ => {}
        }
        let action = self.ui.input(&mut self.frame, input);
        let requests = self.did(action);
        Outcome { requests, report }
    }

    /// Why nothing on this screen can be tapped, if the reason isn't what it shows.
    fn nothing_to_tap(&self) -> Option<ScreenProblem> {
        if !self.screen.on {
            return Some(ScreenProblem::Off);
        }
        let lost = !self.app.is_connected() && !self.frame.can_be_tapped();
        lost.then_some(ScreenProblem::NoConnection)
    }

    fn has(&self, x: i32, y: i32) -> bool {
        let inside = |at: i32, size: u32| u32::try_from(at).is_ok_and(|at| at < size);
        inside(x, self.screen.width) && inside(y, self.screen.height)
    }

    /// A command of `sim`. Who sent [`ScreenCommand::Watch`] gets all reports from then on. Keeping the list is up to the
    /// shell.
    pub fn command(&mut self, command: ScreenCommand) -> (Reply, Outcome<RequestOf<A>>) {
        let mut outcome = Outcome {
            requests: Vec::new(),
            report: None,
        };
        let done = match command {
            ScreenCommand::Tree { style } => {
                let done = Ok(ScreenDone::Tree(self.frame.tree(style)));
                if fits(&done) {
                    done
                } else {
                    Err(ScreenProblem::TreeTooLong { style })
                }
            }
            ScreenCommand::Rules => {
                let broken = self.frame.violations();
                Ok(ScreenDone::Rules(
                    broken.into_iter().map(Into::into).collect(),
                ))
            }
            ScreenCommand::Screenshot { file } => {
                let picture = self.picture();
                let done = Screenshot {
                    file,
                    width: picture.width,
                    height: picture.height,
                };
                let png = picture.png();
                return (Reply::Write { png, done }, outcome);
            }
            ScreenCommand::Tap(target) => self.tap(target, &mut outcome),
            ScreenCommand::Type { text } => self.type_text(text, &mut outcome),
            ScreenCommand::Press(key) => self.press(key, &mut outcome),
            ScreenCommand::Watch => Ok(ScreenDone::Watching),
        };
        (Reply::Say(done), outcome)
    }

    fn tap(
        &mut self,
        target: Target,
        outcome: &mut Outcome<RequestOf<A>>,
    ) -> Result<ScreenDone, ScreenProblem> {
        if let Some(why) = self.nothing_to_tap() {
            return Err(why);
        }
        let tapped = self.ui.tap(&mut self.frame, &target)?;
        let (x, y) = (tapped.x, tapped.y);
        let target = match target {
            Target::At { .. } => self.best_target(tapped.label.as_deref(), x, y),
            by_label => by_label,
        };
        outcome.report = Some(ScreenReport::Tapped(target));
        outcome.requests = self.did(tapped.action);
        let label = tapped.label;
        Ok(ScreenDone::Tapped { label, x, y })
    }

    fn type_text(
        &mut self,
        text: String,
        outcome: &mut Outcome<RequestOf<A>>,
    ) -> Result<ScreenDone, ScreenProblem> {
        if let Some(why) = self.nothing_to_tap() {
            return Err(why);
        }
        let typed = self.ui.type_text(&self.frame, &text)?;
        outcome.report = Some(ScreenReport::Typed { text });
        outcome.requests = self.did(Some(typed.action));
        // The app may have taken only a part of it, such as digits.
        let tree = self.frame.tree(false);
        let nodes = tree.nodes().into_iter().map(|(_, node)| node);
        let mut fields = nodes.filter(|node| node.role == Role::TextField && node.focused);
        let value = fields.next().and_then(|field| field.value.clone());
        Ok(ScreenDone::Typed {
            into: typed.into,
            value: value.unwrap_or(typed.value),
        })
    }

    fn press(
        &mut self,
        key: sim_api::Key,
        outcome: &mut Outcome<RequestOf<A>>,
    ) -> Result<ScreenDone, ScreenProblem> {
        let Some(input) = key_of(key) else {
            let requests = self.app.power().ok_or(ScreenProblem::NoPowerButton)?;
            if !self.app.is_connected() {
                return Err(ScreenProblem::NoConnection);
            }
            outcome.requests = requests;
            outcome.report = Some(ScreenReport::Pressed(key));
            self.show();
            return Ok(ScreenDone::Pressed { key, on: None });
        };
        let before = self.focused();
        *outcome = self.input(Input::Key(input));
        let on = match input {
            Key::Tab | Key::BackTab => self.focused(),
            _ => before,
        };
        Ok(ScreenDone::Pressed { key, on })
    }

    /// The label of what keys go to.
    fn focused(&self) -> Option<String> {
        let tree = self.frame.tree(false);
        let mut nodes = tree.nodes().into_iter().map(|(_, node)| node);
        let focused = nodes.find(|node| node.focused)?;
        Some(focused.label.clone())
    }

    /// The label if that alone finds the element again, or else the position.
    fn best_target(&self, label: Option<&str>, x: i32, y: i32) -> Target {
        let unique = |label: &&str| self.frame.find_to_tap(label).is_ok();
        match label.filter(unique) {
            Some(label) => Target::Label(label.into()),
            None => Target::At { x, y },
        }
    }

    fn did(&mut self, action: Option<A::Action>) -> Vec<RequestOf<A>> {
        match action {
            Some(action) => self.step(Event::Did(action)),
            None => {
                // It may have scrolled, or something else has the focus.
                self.revision += 1;
                Vec::new()
            }
        }
    }

    fn show(&mut self) {
        self.screen.on = self.app.is_on();
        self.frame = self.ui.show(&self.screen, self.app.view());
        self.revision += 1;
    }
}

/// Whether this answer can be sent in one line.
fn fits(answer: &Result<ScreenDone, ScreenProblem>) -> bool {
    let line = Line::<(), _, ()>::Answer {
        id: u64::MAX,
        body: answer,
    };
    encode(&line).is_ok()
}

/// `None` for the power button, which isn't for what is on the screen.
fn key_of(key: sim_api::Key) -> Option<Key> {
    Some(match key {
        sim_api::Key::Power => return None,
        sim_api::Key::Enter => Key::Enter,
        sim_api::Key::Backspace => Key::Backspace,
        sim_api::Key::Tab => Key::Tab,
        sim_api::Key::BackTab => Key::BackTab,
        sim_api::Key::Escape => Key::Escape,
    })
}

fn named(key: Key) -> sim_api::Key {
    match key {
        Key::Enter => sim_api::Key::Enter,
        Key::Backspace => sim_api::Key::Backspace,
        Key::Tab => sim_api::Key::Tab,
        Key::BackTab => sim_api::Key::BackTab,
        Key::Escape => sim_api::Key::Escape,
    }
}
