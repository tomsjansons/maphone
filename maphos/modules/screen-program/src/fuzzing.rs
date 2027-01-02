//! What must hold whatever is done to a screen.
use crate::{App, Event, EventOf, Options, Outcome, Program, Reply, RequestOf};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{Key, Role, ScreenCommand, ScreenDone, ScreenProblem, ScreenReport, Target};
use ui::{Element, Input, Screen, Ui, button, column, field, list, row, text};
use wire::chance::Bytes;

/// A small app with everything that matters: a list that scrolls, two buttons with one label, one that is disabled, and a
/// field that takes only a part of what is typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Form {
    off: bool,
    written: String,
    /// The last button that was tapped.
    tapped: Option<u8>,
    /// What the other program said last.
    told: String,
}

enum Spoken {}

impl wire::Protocol for Spoken {
    type Request = String;
    type Answer = String;
    type Report = String;
}

#[derive(Clone, Debug)]
enum Action {
    Tap(u8),
    Write(String),
    Send,
}

impl App for Form {
    type Action = Action;
    type Protocol = Spoken;

    fn is_on(&self) -> bool {
        !self.off
    }

    fn view(&self) -> Element<Action> {
        let entries = (0..9).map(|n| {
            // The last two are the same.
            let label = format!("Number {}", n.min(7));
            button(label, Action::Tap(n)).key(format!("{n}"))
        });
        let tapped = self.tapped.map_or(String::new(), |n| format!("{n} tapped"));
        column(Vec::from([
            text(self.told.clone()).shorten(1),
            text(tapped),
            list(entries.collect()).gap(4),
            row(Vec::from([
                field("Letters", self.written.clone(), Action::Write)
                    .submit(Action::Send)
                    .width(ui::Size::Fill(1)),
                button("Send", Action::Send).enabled(!self.written.is_empty()),
            ])),
        ]))
    }

    fn step(&mut self, event: EventOf<Self>) -> Vec<String> {
        match event {
            Event::Connected => return Vec::from(["hello".into()]),
            Event::Lost => self.told = "lost".into(),
            Event::Reported(told) => self.told = told,
            Event::Answered { request, answer } => self.told = format!("{request}: {answer}"),
            Event::Unanswered { request } => self.told = format!("{request}?"),
            Event::Did(Action::Tap(n)) => self.tapped = Some(n),
            Event::Did(Action::Write(text)) => {
                let letters = text.chars().filter(|c| c.is_alphabetic());
                self.written = letters.take(9).collect();
            }
            Event::Did(Action::Send) => return Vec::from([core::mem::take(&mut self.written)]),
        }
        Vec::new()
    }

    fn power(&mut self) -> Option<Vec<String>> {
        self.off = !self.off;
        Some(Vec::new())
    }
}

/// Random commands, fingers and messages. Asserted after each of them:
/// - the reply to a command is the one for that command
/// - what is reported, done again on a second screen, gives the same app, the same requests and the same focus. This leaves out
///   scrolling by hand, as nobody is told of that, and taps by position once the two are scrolled differently: a tap by label
///   shows all of the button first, and a finger doesn't
/// - nothing can be tapped or typed while the screen is off, and that is the reason given
/// - a mouse that only passes over the screen changes nothing, and everything that changes the tree raises the revision
/// - the command line is understood or refused
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let bytes = &mut bytes;
    read_options(bytes);
    let screen = Screen {
        width: 400,
        height: 300 + u32::from(bytes.byte()),
        scale: 100,
        ..Screen::A30
    };
    let scrolls = bytes.below(4) == 0;
    let mut together = !scrolls;
    let mut first = Program::new(Ui::new(), Form::default(), screen);
    let mut second = Program::new(Ui::new(), Form::default(), screen);
    while !bytes.is_empty() {
        let tree_before = first.frame().tree(false);
        let (tree, revision) = (first.frame().tree(true), first.revision());
        let (x, y) = (i32::from(bytes.byte()) * 2, i32::from(bytes.byte()) * 3);
        let outcome = match bytes.below(8) {
            0 => {
                let event = choose_event(bytes);
                let requests = first.step(event.clone());
                assert_eq!(requests, second.step(event));
                Outcome {
                    requests: Vec::new(),
                    report: None,
                }
            }
            1 | 2 => {
                let down = first.input(Input::Down { x, y });
                assert_eq!((down.requests, down.report), (Vec::new(), None));
                let (to_x, to_y) = if scrolls { (x, y / 2) } else { (x, y) };
                first.input(Input::Move { x: to_x, y: to_y });
                first.input(Input::Up { x: to_x, y: to_y })
            }
            3 => first.input(Input::Text(choose_text(bytes))),
            4 if scrolls => first.input(Input::Wheel {
                x,
                y,
                by: i32::from(bytes.byte()) - 128,
            }),
            4 => {
                let outcome = first.input(Input::Move { x, y });
                assert_eq!(first.revision(), revision);
                assert_eq!(first.frame().tree(true), tree);
                outcome
            }
            _ => command(&mut first, choose_command(bytes, x, y)),
        };
        assert!(first.revision() > revision || first.frame().tree(true) == tree);
        if let Some(ScreenReport::Tapped(Target::At { .. })) = outcome.report {
            together &= tree_before == second.frame().tree(false);
        }
        if !together {
            continue;
        }
        let mut again = Vec::new();
        if let Some(report) = outcome.report {
            let (reply, outcome) = second.command(report.clone().into());
            assert!(matches!(reply, Reply::Say(Ok(_))), "{report:?}: {reply:?}");
            assert_eq!(outcome.report, Some(report));
            again = outcome.requests;
        }
        assert_eq!(outcome.requests, again);
        assert_eq!(first.app(), second.app());
        assert_eq!(what_is_there(&first), what_is_there(&second));
    }
}

/// Everything but where it is.
fn what_is_there(program: &Program<Form>) -> Vec<(String, Option<String>, bool, bool)> {
    let tree = program.frame().tree(false);
    let nodes = tree.nodes().into_iter().map(|(_, node)| node);
    let parts = nodes.map(|node| {
        let (label, value) = (node.label.clone(), node.value.clone());
        (label, value, node.enabled, node.focused)
    });
    parts.collect()
}

fn command(program: &mut Program<Form>, command: ScreenCommand) -> Outcome<RequestOf<Form>> {
    let (reply, outcome) = program.command(command.clone());
    let fits = match (&command, &reply) {
        (ScreenCommand::Screenshot { .. }, Reply::Write { png, .. }) => png.starts_with(b"\x89PNG"),
        (ScreenCommand::Tree { style }, Reply::Say(Ok(ScreenDone::Tree(tree)))) => {
            *tree == program.frame().tree(*style)
        }
        (ScreenCommand::Press(Key::Power), Reply::Say(Ok(_))) => outcome.report.is_some(),
        (ScreenCommand::Rules, Reply::Say(Ok(ScreenDone::Rules(_))))
        | (ScreenCommand::Watch, Reply::Say(Ok(ScreenDone::Watching)))
        | (ScreenCommand::Press(_), Reply::Say(Ok(ScreenDone::Pressed { .. }))) => true,
        (ScreenCommand::Tap(_) | ScreenCommand::Type { .. }, reply) if program.app().off => {
            let off = Reply::Say(Err(ScreenProblem::Off));
            *reply == off && outcome.report.is_none() && outcome.requests.is_empty()
        }
        (ScreenCommand::Tap(_), Reply::Say(Ok(ScreenDone::Tapped { .. }))) => {
            matches!(outcome.report, Some(ScreenReport::Tapped(_)))
        }
        (ScreenCommand::Type { .. }, Reply::Say(Ok(ScreenDone::Typed { value, .. }))) => {
            *value == program.app().written
        }
        (ScreenCommand::Tap(_) | ScreenCommand::Type { .. }, Reply::Say(Err(_))) => {
            outcome.report.is_none() && outcome.requests.is_empty()
        }
        _ => false,
    };
    assert!(fits, "{command:?} -> {reply:?}, {outcome:?}");
    outcome
}

fn choose_command(bytes: &mut Bytes<'_>, x: i32, y: i32) -> ScreenCommand {
    let labels = ["Number 0", "Number 6", "Number 7", "Letters", "Send", "?"];
    let label = String::from(*bytes.pick(&labels).unwrap_or(&""));
    match bytes.below(16) {
        0 => ScreenCommand::Tree { style: bytes.yes() },
        1 => ScreenCommand::Rules,
        // Drawing takes far longer than everything else.
        2 if bytes.below(16) == 0 => ScreenCommand::Screenshot { file: label },
        2 => ScreenCommand::Watch,
        3..=5 => ScreenCommand::Tap(Target::Label(label)),
        6 => ScreenCommand::Tap(Target::WithRole {
            role: *bytes
                .pick(&[Role::Button, Role::TextField])
                .unwrap_or(&Role::List),
            label,
        }),
        7..=9 => ScreenCommand::Tap(Target::At { x, y }),
        10..=12 => ScreenCommand::Type {
            text: choose_text(bytes),
        },
        _ => ScreenCommand::Press(*bytes.pick(&Key::ALL).unwrap_or(&Key::Power)),
    }
}

fn choose_event(bytes: &mut Bytes<'_>) -> EventOf<Form> {
    let text = choose_text(bytes);
    match bytes.below(5) {
        4 => Event::Unanswered { request: text },
        0 => Event::Connected,
        1 => Event::Lost,
        2 => Event::Reported(text),
        _ => Event::Answered {
            request: text.clone(),
            answer: text,
        },
    }
}

fn choose_text(bytes: &mut Bytes<'_>) -> String {
    let n = usize::from(bytes.below(12));
    String::from_utf8_lossy(bytes.take(n)).into_owned()
}

fn read_options(bytes: &mut Bytes<'_>) {
    let some = [
        "--instance",
        "--size",
        "--theme",
        "a",
        "dark",
        "a30",
        "540x1132@150",
        "0x1",
        "@",
        "1x9999999999",
    ];
    let mut words: Vec<String> = Vec::new();
    for _ in 0..bytes.below(8) {
        words.push(match bytes.pick(&some) {
            Some(word) if bytes.below(4) > 0 => (*word).into(),
            _ => choose_text(bytes),
        });
    }
    if let Ok(Options { screen, .. }) = Options::read(&words) {
        assert!((1..=Screen::LARGEST).contains(&screen.width));
        assert!((1..=Screen::LARGEST).contains(&screen.height));
        assert!((25..=1000).contains(&screen.scale));
    }
}
