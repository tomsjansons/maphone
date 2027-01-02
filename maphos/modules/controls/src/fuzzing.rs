//! The controls with a real world behind them, and a phone that does anything.
use crate::Controls;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{
    CallId, CallsRequest, Choose, Millis, PhoneNumber, Request, TextsRequest, WallTime,
};
use screen_program::{Event, EventOf, Program, Reply};
use sim_api::{
    ClockMode, Rect, ScreenCommand, Situation, Target, WorldCommand, WorldDone, WorldProblem,
};
use ui::{Input, Key, Role, Screen, Theme, Ui};
use wire::chance::Bytes;
use world::{Effect, Event as Happens, Start, World};

const PHONE: u64 = 1;
const US: u64 = 2;

/// Random taps, text and keys, while time passes and a phone asks for things. Asserted after each of them:
/// - no two things that can be tapped have the same label
/// - what is shown is how the world is
/// - the world does what is tapped, or has a good reason
/// - nothing that can be tapped has moved because of something in the world
/// - no rule for every screen is broken
pub fn fuzz(data: &[u8]) {
    fuzz_with(Ui::new(), data);
}

/// The same with a [`Ui`] that was used before. Much faster, as the font is read only once. Gives it back.
pub fn fuzz_with(ui: Ui, data: &[u8]) -> Ui {
    let mut bytes = Bytes::new(data);
    let bytes = &mut bytes;
    let sizes = [
        Screen::A30,
        Screen::MODERN,
        // A wide window, and one that is low.
        Screen {
            width: 1200,
            height: 500,
            scale: 100,
            ..Screen::A30
        },
    ];
    let themes = [Theme::LIGHT, Theme::DARK];
    let screen = bytes.pick(&sizes).copied().unwrap_or(Screen::A30);
    let theme = bytes.pick(&themes).copied().unwrap_or(Theme::LIGHT);
    let mode = if bytes.yes() {
        ClockMode::Real
    } else {
        ClockMode::Manual
    };
    let start = Start {
        mode,
        clock: WallTime::choose(bytes),
        started: 1,
    };
    let mut both = Both {
        world: World::new(start),
        program: Program::new(ui, Controls::default(), screen.theme(theme)),
        id: 0,
        connected: false,
    };
    let now = both.world.at();
    both.happens(Happens::PhoneCame { link: PHONE });
    both.connect();
    let mut passed = now;
    while !bytes.is_empty() {
        match bytes.below(12) {
            0 => {
                both.happens(Happens::ControlLeft { link: US });
                both.program.step(Event::Lost);
                both.connected = false;
                both.check();
                both.connect();
            }
            1 | 2 => {
                let request = match bytes.below(4) {
                    0 => Request::Calls(CallsRequest::HangUp {
                        call: CallId(bytes.below(6).into()),
                    }),
                    1 => Request::Calls(CallsRequest::Answer {
                        call: CallId(bytes.below(6).into()),
                    }),
                    what => {
                        let few = ["+99900000001", "+1"].map(PhoneNumber::new);
                        let few = bytes.pick(&few).cloned().and_then(Result::ok);
                        let number = few.unwrap_or_else(|| PhoneNumber::choose(bytes));
                        if what == 2 {
                            Request::Calls(CallsRequest::Start { number })
                        } else {
                            let long = "š".repeat(device_api::MAX_TEXT);
                            let bodies = ["Ceļā", " ", "x\ny\n", &long];
                            let body = String::from(*bytes.pick(&bodies).unwrap_or(&"b"));
                            Request::Texts(TextsRequest::Send { to: number, body })
                        }
                    }
                };
                both.id += 1;
                both.happens(Happens::Asked {
                    link: PHONE,
                    id: both.id,
                    request,
                });
            }
            3 if mode == ClockMode::Real => {
                passed = passed.plus(Millis(u64::from(bytes.byte()) * 50));
                both.happens(Happens::Tick { at: passed });
            }
            3 | 4 => {
                let long = "š".repeat(device_api::MAX_TEXT + 1);
                let texts = ["Kad būsi mājās?", "a", " ", "x y\n", &long];
                let text = String::from(*bytes.pick(&texts).unwrap_or(&"b"));
                let asked = both.program.input(Input::Text(text)).requests;
                both.tell(asked);
            }
            5 => {
                let keys = [Key::Enter, Key::Backspace, Key::Tab, Key::BackTab];
                let key = *bytes.pick(&keys).unwrap_or(&Key::Escape);
                let asked = both.program.input(Input::Key(key)).requests;
                both.tell(asked);
            }
            _ => {
                let buttons = both.buttons();
                let Some(label) = bytes.pick(&buttons).cloned() else {
                    continue;
                };
                let tap = ScreenCommand::Tap(Target::Label(label));
                let (reply, outcome) = both.program.command(tap);
                if let Reply::Say(Err(why)) = reply {
                    panic!("{why}\n{}", both.program.frame().tree(false));
                }
                both.tell(outcome.requests);
            }
        }
        both.check();
    }
    both.program.into_ui()
}

struct Both {
    world: World,
    program: Program<Controls>,
    id: u64,
    connected: bool,
}

impl Both {
    fn connect(&mut self) {
        let asked = self.program.step(Event::Connected);
        assert_eq!(asked, [WorldCommand::Watch]);
        self.tell(asked);
        self.connected = true;
    }

    /// The controls hear of something, and nothing moves by that under the mouse.
    fn hears(&mut self, event: EventOf<Controls>) -> Vec<WorldCommand> {
        let before = self.connected.then(|| self.places());
        let asked = self.program.step(event);
        if let Some(before) = before {
            let now = self.places();
            for (label, place) in &before {
                // The buttons of a call go with it.
                let there = now.iter().find(|(one, _)| one == label);
                assert!(there.is_none_or(|(_, now)| now == place), "{label} moved");
            }
            for (label, place) in &now {
                let under = before
                    .iter()
                    .find(|(one, old)| one != label && meet(*old, *place).is_some());
                assert_eq!(under, None, "{label} is there now, without a click between");
            }
        }
        asked
    }

    /// Where a click hits something. Worked out from the lists around it, as asking for the style of everything takes long.
    fn places(&self) -> Vec<(String, Rect)> {
        let tree = self.program.frame().tree(false);
        let mut found = Vec::new();
        let mut open = Vec::from([(&tree.root, tree.root.rect)]);
        while let Some((node, around)) = open.pop() {
            let Some(seen) = meet(node.rect, around) else {
                continue;
            };
            if BUTTONS.contains(&node.role) {
                found.push((node.label.clone(), seen));
            }
            open.extend(node.children.iter().map(|child| (child, seen)));
        }
        found
    }

    /// Something happens in the world, and the controls hear of it.
    fn happens(&mut self, event: Happens) -> Vec<Result<WorldDone, WorldProblem>> {
        let mut replies = Vec::new();
        for effect in self.world.step(event) {
            match effect {
                Effect::Show { body, .. } => {
                    assert_eq!(self.hears(Event::Reported(body)), []);
                }
                Effect::Reply { body, .. } => replies.push(body),
                _ => {}
            }
        }
        replies
    }

    fn tell(&mut self, mut commands: Vec<WorldCommand>) {
        let mut steps = 0;
        while let Some(command) = commands.pop() {
            steps += 1;
            assert!(steps < 5, "it never ends");
            self.id += 1;
            let replies = self.happens(Happens::Command {
                link: US,
                id: self.id,
                command: command.clone(),
            });
            for answer in replies {
                if let Err(why) = &answer {
                    assert!(is_fine(why), "{command:?}: {why}");
                }
                commands.extend(self.hears(Event::Answered {
                    request: command.clone(),
                    answer,
                }));
            }
        }
    }

    fn situation(&self) -> Situation {
        let command = WorldCommand::Situation;
        let (link, id) = (US, 0);
        let mut world = self.world.clone();
        let effects = world.step(Happens::Command { link, id, command });
        let mut found = effects.into_iter().filter_map(|effect| match effect {
            Effect::Reply {
                body: Ok(WorldDone::Situation(now)),
                ..
            } => Some(now),
            _ => None,
        });
        found.next().expect("the world always answers that")
    }

    fn buttons(&self) -> Vec<String> {
        let tree = self.program.frame().tree(false);
        let nodes = tree.nodes().into_iter().map(|(_, node)| node);
        let can = nodes.filter(|node| BUTTONS.contains(&node.role) && node.enabled);
        can.map(|node| node.label.clone()).collect()
    }

    fn check(&self) {
        let buttons = self.buttons();
        let different: BTreeSet<&String> = buttons.iter().collect();
        assert_eq!(
            different.len(),
            buttons.len(),
            "two are the same\n{}",
            self.program.frame().tree(false)
        );
        let broken = self.program.frame().violations();
        assert!(
            broken.is_empty(),
            "{broken:?}\n{}",
            self.program.frame().tree(false)
        );
        let shown = self.program.app().shown.clone();
        assert_eq!(shown.is_some(), self.connected);
        if let Some(mut shown) = shown {
            let now = self.situation();
            if now.mode == ClockMode::Real {
                // Time alone is told once a minute.
                let minute = |one: &Situation| one.clock.utc_ms().div_euclid(60_000);
                assert_eq!(minute(&shown), minute(&now));
                (shown.at, shown.clock) = (now.at, now.clock);
            }
            assert_eq!(shown, now);
        }
    }
}

const BUTTONS: [Role; 3] = [Role::Button, Role::TextField, Role::Switch];

/// What lies in both.
fn meet(a: Rect, b: Rect) -> Option<Rect> {
    let both = |a: i32, long: u32, b: i32, other: u32| {
        let end = a.saturating_add_unsigned(long);
        let end = end.min(b.saturating_add_unsigned(other));
        let length = u32::try_from(end.saturating_sub(a.max(b))).ok()?;
        (length > 0).then_some((a.max(b), length))
    };
    let (x, width) = both(a.x, a.width, b.x, b.width)?;
    let (y, height) = both(a.y, a.height, b.y, b.height)?;
    Some(Rect {
        x,
        y,
        width,
        height,
    })
}

/// All others would mean that a button offers what can't be.
fn is_fine(why: &WorldProblem) -> bool {
    matches!(
        why,
        WorldProblem::NoNetwork
            | WorldProblem::Missing(_)
            | WorldProblem::Busy
            | WorldProblem::AlreadyTalking(_)
            | WorldProblem::WhichCall(_)
            | WorldProblem::TooManyTexts
            | WorldProblem::NoSuchTime
    )
}
