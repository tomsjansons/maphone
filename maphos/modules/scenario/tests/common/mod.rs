//! The real world, and a small phone with a screen, as the phone service isn't needed here.
#![allow(dead_code)] // Each test file uses a part of it.
use device_api::*;
use scenario::{Event as RunEvent, *};
use sim_api::*;
use std::collections::BTreeMap;
use world::{Effect, Event, Start, World};

const PHONE: u64 = 1;
const SIM: u64 = 2;
const WATCHER: u64 = 3;

pub struct Outside {
    pub world: World,
    /// What the phone knows, from reports.
    at: Millis,
    call: Option<Call>,
    text: Option<String>,
    battery: u8,
    ended: bool,
    id: u64,
    /// What a watcher is told.
    pub told: Vec<WorldReport>,
    /// Everything that was asked for, in short.
    pub steps: Vec<String>,
    pub broken: Vec<BrokenRule>,
    /// How often the power button was pressed.
    pub pressed: u32,
}

impl Outside {
    pub fn new() -> Self {
        Self::with(ClockMode::Manual)
    }

    pub fn with(mode: ClockMode) -> Self {
        let mut outside = Self {
            world: World::new(Start {
                mode,
                clock: WallTime::new(1_799_046_000_000, 120).unwrap(),
                started: 1,
            }),
            at: Millis(0),
            call: None,
            text: None,
            battery: 80,
            ended: false,
            id: 0,
            told: vec![],
            steps: vec![],
            broken: vec![],
            pressed: 0,
        };
        outside.event(Event::PhoneCame { link: PHONE });
        outside
    }

    pub fn watch(&mut self) -> Situation {
        self.id += 1;
        match self.event(Event::Command {
            link: WATCHER,
            id: self.id,
            command: WorldCommand::Watch,
        }) {
            Some(Ok(WorldDone::Situation(situation))) => situation,
            other => panic!("{other:?}"),
        }
    }

    pub fn situation(&mut self) -> Situation {
        match self.tell(WorldCommand::Situation) {
            Ok(WorldDone::Situation(situation)) => situation,
            other => panic!("{other:?}"),
        }
    }

    pub fn tell(&mut self, command: WorldCommand) -> Result<WorldDone, WorldProblem> {
        self.id += 1;
        self.event(Event::Command {
            link: SIM,
            id: self.id,
            command,
        })
        .expect("a reply")
    }

    pub fn event(&mut self, event: Event) -> Option<Result<WorldDone, WorldProblem>> {
        let mut reply = None;
        for effect in self.world.step(event) {
            match effect {
                Effect::Reply { body, .. } => reply = Some(body),
                Effect::Show {
                    link: WATCHER,
                    body,
                } => self.told.push(body),
                Effect::Report { body, .. } => {
                    self.at = body.at;
                    match body.report {
                        Report::Call(call) => {
                            self.ended = call.state.is_over();
                            self.call = Some(call).filter(|call| !call.state.is_over());
                        }
                        Report::Texts(TextsReport::Received(text)) => self.text = Some(text.body),
                        Report::Battery(battery) => self.battery = battery.level.get(),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        reply
    }

    fn ask(&mut self, request: Request) {
        self.id += 1;
        self.event(Event::Asked {
            link: PHONE,
            id: self.id,
            request,
        });
    }

    /// While a call is active, the phone wants to be woken each second, to show how long it lasts.
    fn settle(&mut self) {
        self.at = self.world.at();
        if let Some(since) = self.call.as_ref().and_then(|call| call.state.since()) {
            let passed = self.at.since(since).whole_secs();
            let at = Some(since.plus(Millis::secs(passed + 1)));
            self.ask(Request::WakeAt { at });
        }
    }

    pub fn tree(&self) -> Tree {
        let mut labels = vec![];
        if let Some(call) = &self.call {
            labels.push((Role::Label, "Mum".to_string()));
            labels.push(match call.state.since() {
                Some(since) => {
                    let secs = self.at.since(since).whole_secs();
                    (Role::Label, format!("{:02}:{:02}", secs / 60, secs % 60))
                }
                None => (Role::Button, "Answer".into()),
            });
            labels.push((Role::Button, "Hang up".into()));
        }
        if self.ended {
            labels.push((Role::Label, "Call ended".into()));
        }
        labels.extend(self.text.clone().map(|text| (Role::Label, text)));
        let on = self.battery > 0;
        let children = labels.into_iter().zip(1..).map(|((role, label), n)| {
            let paint = (label == "Answer").then(|| Paint {
                color: Color::rgb(26, 127, 55),
                theme: Some("accept".into()),
            });
            node(n, role, &label, paint)
        });
        let mut root = node(0, Role::Window, "", None);
        root.children = children.filter(|_| on).collect();
        Tree {
            width: 540,
            height: 1132,
            scale: 100,
            on,
            theme: theme(),
            root,
        }
    }

    fn screen(&mut self, command: ScreenCommand) -> Result<ScreenDone, ScreenProblem> {
        match command {
            ScreenCommand::Tree { .. } => Ok(ScreenDone::Tree(self.tree())),
            ScreenCommand::Rules => Ok(ScreenDone::Rules(self.broken.clone())),
            ScreenCommand::Tap(Target::Label(label) | Target::WithRole { label, .. }) => {
                let tree = self.tree();
                let found = tree.labelled(&label);
                let Some(node) = found.first() else {
                    return Err(ScreenProblem::NoLabel {
                        label,
                        there_are: vec!["Answer".into()],
                    });
                };
                let button = node.role == Role::Button;
                if let Some(call) = self.call.as_ref().map(|call| call.id) {
                    match label.as_str() {
                        "Answer" => self.ask(Request::Calls(CallsRequest::Answer { call })),
                        "Hang up" => self.ask(Request::Calls(CallsRequest::HangUp { call })),
                        _ => {}
                    }
                }
                Ok(ScreenDone::Tapped {
                    label: button.then_some(label),
                    x: 1,
                    y: 1,
                })
            }
            ScreenCommand::Tap(Target::At { x, y }) => Ok(ScreenDone::Tapped { label: None, x, y }),
            ScreenCommand::Press(Key::Power) => {
                self.pressed += 1;
                let (key, on) = (Key::Power, None);
                Ok(ScreenDone::Pressed { key, on })
            }
            _ => Err(ScreenProblem::NoField),
        }
    }

    /// Does one step, as the program `sim` will.
    pub fn answer(&mut self, next: Next) -> RunEvent {
        match next {
            Next::Quiet => {
                self.settle();
                RunEvent::Quiet
            }
            Next::World(command) => {
                self.steps.push(format!("{command:?}"));
                RunEvent::World(self.tell(command))
            }
            Next::Screen(_, command) => {
                self.steps.push(format!("{command:?}"));
                RunEvent::Screen(self.screen(command))
            }
            Next::Log => RunEvent::Logged,
            // There are no programs here, only values.
            Next::Program(..) => RunEvent::Program,
            Next::Sleep(nap) => {
                self.steps.push(format!("Sleep {}", nap.0));
                // The laptop's clock has gone on. The shell of the world tells it that.
                let at = self.world.at().plus(nap);
                self.event(Event::Tick { at });
                RunEvent::Slept
            }
            Next::End(_) => panic!("the end needs no answer"),
        }
    }

    /// Plays all of it. Gives what was told, and how it ended.
    pub fn play(&mut self, text: &str) -> (Vec<String>, Result<(), Failed>) {
        let mut run = Run::new(read(text).unwrap());
        let mut told = vec![];
        let mut event = RunEvent::Begin;
        loop {
            let turn = run.step(event);
            told.extend(turn.told.map(|told| told.to_string()));
            match turn.next {
                Next::End(result) => return (told, result),
                next => event = self.answer(next),
            }
        }
    }

    #[track_caller]
    pub fn passes(&mut self, text: &str) -> Vec<String> {
        let (told, result) = self.play(text);
        if let Err(failed) = result {
            panic!("{failed}\n{}", self.tree());
        }
        told
    }

    #[track_caller]
    pub fn fails(&mut self, text: &str) -> String {
        self.play(text).1.expect_err("it should fail").to_string()
    }
}

/// The colours that the small phone has names for.
pub fn theme() -> BTreeMap<String, Color> {
    let named = |(name, r, g, b): (&str, u8, u8, u8)| (name.into(), Color::rgb(r, g, b));
    [
        ("accept", 26, 127, 55),
        ("danger", 190, 30, 30),
        ("text", 0, 0, 0),
    ]
    .map(named)
    .into()
}

pub fn node(id: u32, role: Role, label: &str, background: Option<Paint>) -> Node {
    let white = Paint {
        color: Color::rgb(255, 255, 255),
        theme: None,
    };
    let rect = Rect {
        x: 10,
        y: 20,
        width: 200,
        height: 72,
    };
    Node {
        id: NodeId(id),
        role,
        label: label.into(),
        value: None,
        enabled: true,
        focused: false,
        rect,
        style: Some(Style {
            color: Some(white),
            background,
            behind: None,
            font: Some("Inter".into()),
            font_size: Some(24),
            font_weight: Some(400),
            border: None,
            radius: 8,
            padding: [0; 4],
            opacity: 255,
            visible: Some(rect),
            text_cut_off: false,
            covered_by: vec![],
        }),
        children: vec![],
    }
}
