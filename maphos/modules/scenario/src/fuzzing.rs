//! What must hold for any text, any screen and any reply.
use crate::*;
use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::{
    Battery, CallId, CallState, Choose, Device, MAX_TEXT, Millis, Network, Percent, RequestKind,
    WallTime,
};
use sim_api::{
    Border, BrokenRule, Color, Coverage, Fault, FaultKind, FaultOn, Key, Node, NodeId, OtherSide,
    Paint, Rect, Role, ScreenCommand, ScreenDone, ScreenProblem, ScreenReport, Screenshot,
    SetClock, Situation, Style, Target, Tree, Who, WorldCommand, WorldDone, WorldProblem,
    WorldReport,
};
use wire::chance::Bytes;

/// One of these, as the first byte says:
/// - any text can be read or says why not, and what was read is the same after writing and reading it again
/// - any command is the same after writing and reading it
/// - any run comes to an end, with any replies, and does its commands in their order
/// - any screen can be judged, and a thing is never so and not so
/// - any recording can be read, and lasts as long as what was recorded
/// - whatever is heard while programs come and go, nothing is asked of one that is gone when it is played
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    match bytes.below(7) {
        0 => text(&String::from_utf8_lossy(bytes.take(usize::MAX))),
        1 => {
            let mut all = String::new();
            while !bytes.is_empty() {
                all.push_str(&some_words(&mut bytes));
                all.push('\n');
            }
            text(&all);
        }
        2 => {
            while !bytes.is_empty() {
                let command = choose_command(&mut bytes);
                let written = command.to_string();
                assert_eq!(Command::from_line(&written), Ok(Some(command)), "{written}");
            }
        }
        3 => play(&mut bytes),
        4 => {
            while !bytes.is_empty() {
                judge(&mut bytes);
            }
        }
        5 => record(&mut bytes),
        _ => come_and_go(&mut bytes),
    }
}

fn text(text: &str) {
    match read(text) {
        Ok(lines) => {
            let written: Vec<String> = lines.iter().map(|l| l.command.to_string()).collect();
            let again = read(&written.join("\n")).expect("what was written can be read");
            let commands = |lines: Vec<Line>| -> Vec<Command> {
                lines.into_iter().map(|line| line.command).collect()
            };
            assert_eq!(commands(again), commands(lines), "{written:?}");
        }
        Err(problems) => {
            for problem in problems {
                assert!(problem.line.is_some_and(|n| n <= text.lines().count()));
                assert!(!problem.wrong.is_empty() && !problem.possible.is_empty());
            }
        }
    }
    // As a shell hands it over, the words can be anything.
    let words: Vec<&str> = text.split('\n').collect();
    if let Ok(command) = Command::from_shell(&words) {
        let written = command.to_string();
        assert_eq!(Command::from_line(&written), Ok(Some(command)), "{words:?}");
    }
}

/// A line made of words that mean something, often in a wrong order.
fn some_words(bytes: &mut Bytes<'_>) -> String {
    const MORE: [&str; 30] = [
        "from",
        "side",
        "of",
        "hangs",
        "up",
        "answers",
        "+1h",
        "14:30",
        "2027-01-04",
        "+02:00",
        "on",
        "off",
        "4g",
        "3",
        "100%",
        "calls",
        "call-start",
        "fails",
        "times",
        "not",
        "within",
        "10s",
        "height",
        ">=",
        "color",
        "theme.accept",
        "#1a7f37",
        "10,-20",
        "--style",
        "\"",
    ];
    if bytes.yes() {
        // A right one, with perhaps something added.
        let usage = bytes.pick(GUIDE).map_or("", |usage| usage.example);
        let more = bytes.pick(&MORE).filter(|_| bytes.yes());
        return alloc::format!("{usage} {}", more.unwrap_or(&""));
    }
    let mut words = Vec::new();
    for _ in 0..bytes.below(8) {
        words.push(match bytes.below(6) {
            0 => bytes
                .pick(GUIDE)
                .map_or("", |usage| usage.begins)
                .to_owned(),
            1 => crate::words::Quoted(&some_text(bytes)).to_string(),
            2 => some_text(bytes),
            _ => bytes.pick(&MORE).map_or("", |word| word).to_owned(),
        });
    }
    words.join(" ")
}

/// Never empty.
fn some_text(bytes: &mut Bytes<'_>) -> String {
    const TEXTS: [&str; 8] = [
        "Answer",
        "Kad būsi mājās?",
        "off",
        "within",
        "a \"b\" \\",
        "#",
        "two\nlines",
        "\u{1}",
    ];
    if bytes.yes() {
        return bytes.pick(&TEXTS).map_or("", |text| text).to_owned();
    }
    let n = usize::from(bytes.below(12)) + 1;
    let text = String::from_utf8_lossy(bytes.take(n)).into_owned();
    if text.is_empty() { "x".into() } else { text }
}

fn some_who(bytes: &mut Bytes<'_>) -> Who {
    match bytes.below(4) {
        0 => Who::Hidden,
        1 => Who::Number(device_api::PhoneNumber::choose(bytes)),
        _ => Who::from_word(&some_text(bytes)),
    }
}

fn choose_command(bytes: &mut Bytes<'_>) -> Command {
    let window = if bytes.below(4) == 0 {
        Window::Controls
    } else {
        Window::Phone
    };
    if bytes.below(16) == 0 {
        return some_deed(bytes);
    }
    Command::World(match bytes.below(18) {
        0 => WorldCommand::CallFrom {
            who: some_who(bytes),
        },
        1 => WorldCommand::TextFrom {
            who: some_who(bytes),
            body: some_text(bytes).chars().take(MAX_TEXT).collect(),
        },
        2 => WorldCommand::OtherSide {
            who: bytes.yes().then(|| some_who(bytes)),
            does: match bytes.below(3) {
                0 => OtherSide::Answers,
                1 => OtherSide::HangsUp,
                _ => OtherSide::LosesLine,
            },
        },
        3 => WorldCommand::Battery {
            level: Percent::choose(bytes),
        },
        4 => WorldCommand::Charging { on: bytes.yes() },
        5 => WorldCommand::Network(match bytes.below(4) {
            0 => Coverage::None,
            1 => Coverage::Slow,
            2 => Coverage::Good,
            _ => match Network::choose(bytes) {
                Network::None => Coverage::None,
                on @ Network::On { .. } => Coverage::Exactly(on),
            },
        }),
        6 => {
            let by = if bytes.yes() {
                Millis(bytes.number())
            } else {
                Millis::choose(bytes)
            };
            if bytes.yes() {
                WorldCommand::TimeBy { by }
            } else {
                WorldCommand::TimeSkip { by }
            }
        }
        7 => WorldCommand::SetClock(match bytes.below(3) {
            0 => SetClock::Exactly(WallTime::choose(bytes)),
            1 => SetClock::Local(WallTime::choose(bytes).local()),
            _ => SetClock::TimeOfDay {
                hour: bytes.below(24),
                minute: bytes.below(60),
            },
        }),
        8 => WorldCommand::Device {
            device: Device::choose(bytes),
            here: bytes.yes(),
        },
        9 => WorldCommand::Fault(Fault {
            on: match bytes.pick(&RequestKind::ALL) {
                Some(kind) if bytes.yes() => FaultOn::Request(*kind),
                _ => FaultOn::Device(Device::choose(bytes)),
            },
            kind: match bytes.below(3) {
                0 => FaultKind::Fails,
                1 => FaultKind::Ignored,
                _ => FaultKind::AnswerLost,
            },
            times: bytes.yes().then(|| u32::from(bytes.byte())),
        }),
        10 => WorldCommand::NoFaults,
        11 => WorldCommand::Situation,
        12 => return Command::Log,
        other => {
            let act = match other {
                13 => Act::Tree {
                    style: bytes.yes(),
                    json: bytes.yes(),
                },
                14 => Act::Screenshot {
                    file: some_text(bytes).replace('\0', "0"),
                },
                15 => match bytes.below(3) {
                    0 => Act::Type {
                        text: some_text(bytes),
                    },
                    1 => Act::Press(some_key(bytes)),
                    _ => Act::Tap(some_target(bytes)),
                },
                16 => Act::Expect(some_expect(bytes)),
                _ => Act::Wait {
                    what: some_expect(bytes),
                    within: if bytes.yes() {
                        DEFAULT_WAIT
                    } else {
                        Millis::choose(bytes)
                    },
                },
            };
            return Command::Screen(window, act);
        }
    })
}

fn some_i32(bytes: &mut Bytes<'_>) -> i32 {
    let n = bytes.number().to_le_bytes();
    let [a, b, c, d, small, ..] = n;
    if small < 128 {
        i32::from(small) - 20
    } else {
        i32::from_le_bytes([a, b, c, d])
    }
}

fn some_name(bytes: &mut Bytes<'_>) -> Named {
    Named {
        role: bytes
            .pick(&crate::find::ROLES)
            .filter(|_| bytes.yes())
            .map(|(_, role)| *role),
        label: some_text(bytes),
    }
}

fn some_deed(bytes: &mut Bytes<'_>) -> Command {
    let deed = if bytes.yes() {
        Deed::Kill
    } else {
        Deed::Restart
    };
    let program = bytes.pick(&Program::ALL).copied();
    Command::Program(deed, program.unwrap_or(Program::World))
}

fn some_target(bytes: &mut Bytes<'_>) -> Target {
    if bytes.yes() {
        return Target::At {
            x: some_i32(bytes),
            y: some_i32(bytes),
        };
    }
    let Named { role, label } = some_name(bytes);
    match role {
        Some(role) => Target::WithRole { role, label },
        None => Target::Label(label),
    }
}

fn some_key(bytes: &mut Bytes<'_>) -> Key {
    bytes.pick(&Key::ALL).copied().unwrap_or(Key::Power)
}

fn some_expect(bytes: &mut Bytes<'_>) -> Expect {
    match bytes.below(6) {
        0 => Expect::Lit(bytes.yes()),
        1 => Expect::Rules,
        2 => Expect::Text {
            what: some_name(bytes),
            there: bytes.yes(),
        },
        _ => Expect::Element {
            which: some_name(bytes),
            check: some_check(bytes),
        },
    }
}

const COLORS: [Color; 3] = [
    Color::rgb(0, 0, 0),
    Color::rgb(26, 127, 55),
    Color {
        r: 1,
        g: 2,
        b: 3,
        a: 4,
    },
];

fn some_check(bytes: &mut Bytes<'_>) -> Check {
    let same = bytes.yes();
    match bytes.below(6) {
        0 => Check::Enabled,
        1 => Check::Disabled,
        2 => Check::Focused,
        3 => Check::Paint {
            of: bytes
                .pick(&crate::expect::PAINTS)
                .map_or(Paints::Whole, |(_, of)| *of),
            same,
            shade: match bytes.pick(&COLORS) {
                Some(color) if bytes.yes() => Shade::Exactly(*color),
                _ if bytes.below(8) == 0 => Shade::Theme("acept".into()),
                _ => Shade::Theme("accept".into()),
            },
        },
        4 => Check::Words {
            of: if bytes.yes() {
                Words::Value
            } else {
                Words::Font
            },
            same,
            text: if bytes.below(4) == 0 {
                String::new()
            } else {
                some_text(bytes)
            },
        },
        _ => Check::Number {
            of: bytes
                .pick(&crate::expect::LENGTHS)
                .map_or(Length::Width, |(_, of)| *of),
            is: bytes
                .pick(&crate::expect::COMPARISONS)
                .map_or(Comparison::Equal, |(_, is)| *is),
            than: some_i32(bytes).into(),
        },
    }
}

fn some_tree(bytes: &mut Bytes<'_>, style: bool) -> Tree {
    let paint = |bytes: &mut Bytes<'_>| {
        let color = bytes.pick(&COLORS).copied().unwrap_or(Color::rgb(0, 0, 0));
        bytes.yes().then(|| Paint {
            color,
            theme: bytes.yes().then(|| "accept".into()),
        })
    };
    let mut node = |id: u32| Node {
        id: NodeId(id),
        role: if bytes.yes() {
            Role::TextField
        } else {
            Role::Button
        },
        label: if bytes.below(4) == 0 {
            String::new()
        } else {
            some_text(bytes)
        },
        value: bytes.yes().then(|| some_text(bytes)),
        enabled: bytes.yes(),
        focused: bytes.yes(),
        rect: Rect {
            x: some_i32(bytes),
            y: some_i32(bytes),
            width: bytes.byte().into(),
            height: bytes.byte().into(),
        },
        style: style.then(|| Style {
            color: paint(bytes),
            background: paint(bytes),
            behind: None,
            font: bytes.yes().then(|| "Inter".into()),
            font_size: bytes.yes().then(|| bytes.byte().into()),
            font_weight: bytes.yes().then(|| bytes.byte().into()),
            border: paint(bytes).map(|paint| Border { width: 1, paint }),
            radius: bytes.byte().into(),
            padding: [0; 4],
            opacity: match bytes.below(4) {
                0 => bytes.byte(),
                _ => 255,
            },
            visible: bytes.yes().then(|| some_area(bytes)),
            text_cut_off: false,
            covered_by: (1..4).filter(|_| bytes.yes()).map(NodeId).collect(),
        }),
        children: Vec::new(),
    };
    let mut root = node(0);
    root.children = (1..4).map(node).collect();
    Tree {
        width: 540,
        height: 1132,
        scale: 100,
        on: bytes.below(8) > 0,
        theme: [("accept".into(), COLORS[1])].into(),
        root,
    }
}

/// Small, so that it often covers others, or is covered. Sometimes empty.
fn some_area(bytes: &mut Bytes<'_>) -> Rect {
    Rect {
        x: bytes.below(3).into(),
        y: bytes.below(3).into(),
        width: bytes.below(5).into(),
        height: bytes.below(5).into(),
    }
}

/// Whether one of its pixels can be seen, by looking at each.
fn can_be_seen(tree: &Tree, node: &Node) -> bool {
    let Some(style) = node.style.as_ref() else {
        return false;
    };
    let nodes = tree.nodes();
    let hides = |x, y| {
        nodes.iter().any(|(_, other)| {
            let look = other.style.as_ref();
            let filled = look.and_then(|look| Some((look, look.background.as_ref()?)));
            other.id != node.id
                && style.covered_by.contains(&other.id)
                && filled.is_some_and(|(look, paint)| {
                    paint.color.a == 255
                        && look.opacity == 255
                        && look.visible.is_some_and(|area| area.contains(x, y))
                })
        })
    };
    let pixels = (0..8).flat_map(|x| (0..8).map(move |y| (x, y)));
    node.rect.width > 0
        && node.rect.height > 0
        && style.opacity > 0
        && style.visible.is_some_and(|area| {
            let mut inside = pixels.filter(|(x, y)| area.contains(*x, *y));
            inside.any(|(x, y)| !hides(x, y))
        })
}

fn judge(bytes: &mut Bytes<'_>) {
    let tree = some_tree(bytes, true);
    let named = some_name(bytes);
    let so = |what: Expect| match what.judge(&tree) {
        Ok(()) => true,
        Err(mismatch) => {
            assert!(!mismatch.instead.is_empty());
            assert_eq!(mismatch.expected, what.to_string());
            false
        }
    };
    let there = |there| {
        let what = named.clone();
        so(Expect::Text { what, there })
    };
    let found = named.seen(&tree);
    let how_many = found.len();
    assert!(found.iter().all(|node| can_be_seen(&tree, node)));
    let all = named.all(&tree);
    assert_eq!(
        all.iter().any(|node| can_be_seen(&tree, node)),
        how_many > 0
    );
    assert_eq!((there(true), there(false)), (how_many > 0, how_many == 0));
    assert_ne!(so(Expect::Lit(true)), so(Expect::Lit(false)));
    let check = some_check(bytes);
    let which = named.clone();
    let what = Expect::Element {
        which,
        check: check.clone(),
    };
    let why = what.judge(&tree).err().map(|why| why.instead);
    let opposite = match check.clone() {
        Check::Enabled => Check::Disabled,
        Check::Disabled => Check::Enabled,
        Check::Paint { of, same, shade } => Check::Paint {
            of,
            same: !same,
            shade,
        },
        Check::Words { of, same, text } => Check::Words {
            of,
            same: !same,
            text,
        },
        Check::Focused | Check::Number { .. } => return,
    };
    let is = |check| {
        let which = named.clone();
        so(Expect::Element { which, check })
    };
    let (is, isnt) = (is(check), is(opposite));
    assert!(!(is && isnt), "so and not so");
    match how_many {
        0 => assert!(!is && !isnt),
        // Neither, if it has no such colour or text, or if the theme hasn't.
        1 => assert!(
            is || isnt
                || why.is_some_and(|why| {
                    why == "it has none" || why.starts_with("the theme has no colour acept")
                })
        ),
        // They can differ, and then it isn't clear which one is meant.
        _ => {}
    }
}

/// How often the time may stop within one command.
const STOPS: u32 = 20;

fn play(bytes: &mut Bytes<'_>) {
    let lines: Vec<Line> = (1..=usize::from(bytes.below(6)))
        .map(|number| Line {
            number: Some(number),
            command: choose_command(bytes),
        })
        .collect();
    let mut run = Run::new(lines.clone());
    run.most_stops = STOPS;
    run.most_looks = STOPS;
    let real = bytes.below(4) == 0;
    let (mut done, mut steps) = (0, 0);
    let mut now = Millis(0);
    let mut moved = Millis(0);
    let mut honest = true;
    let mut event = Event::Begin;
    let result = loop {
        steps += 1;
        // Each stop of the time takes three steps at most: to move it, to wait and to look.
        assert!(steps <= (lines.len() + 1) * 3 * 25, "it never ends");
        let turn = run.step(event);
        if let Some(told) = turn.told {
            assert_eq!(Some(&told.line), lines.get(done), "one after the other");
            if let Command::World(WorldCommand::TimeBy { by }) = told.line.command {
                assert!(!honest || moved == by, "all of the time has passed");
            }
            if let (Command::Screen(_, Act::Wait { within, .. }), Done::After(waited)) =
                (&told.line.command, &told.done)
            {
                assert!(!honest || moved == *waited, "it says how long it was");
                assert!(!honest || waited <= within, "and that isn't too long");
            }
            (moved, honest) = (Millis(0), true);
            done += 1;
        }
        event = match turn.next {
            Next::End(result) => break result,
            next => match lie(bytes) {
                Some(event) => {
                    honest = false;
                    event
                }
                None => reply(bytes, next, real, &mut now, &mut moved),
            },
        };
    };
    match &result {
        Ok(()) => assert_eq!(done, lines.len()),
        Err(failed) => assert_eq!(failed.line.as_ref(), lines.get(done)),
    }
    let again = run.step(Event::Quiet);
    assert_eq!(again.next, Next::End(result), "the end is the end");
}

/// Sometimes, something that wasn't asked, or that isn't possible.
fn lie(bytes: &mut Bytes<'_>) -> Option<Event> {
    if bytes.byte() != 1 {
        return None;
    }
    Some(match bytes.below(7) {
        5 => Event::Program,
        0 => Event::World(Ok(WorldDone::Time {
            at: Millis::choose(bytes),
            target: Millis::choose(bytes),
            clock: WallTime::choose(bytes),
        })),
        1 => Event::Screen(Ok(ScreenDone::Watching)),
        2 => Event::Quiet,
        3 => Event::Trouble("the phone doesn't answer".into()),
        4 => Event::Slept,
        _ => Event::Logged,
    })
}

fn reply(
    bytes: &mut Bytes<'_>,
    to: Next,
    real: bool,
    now: &mut Millis,
    moved: &mut Millis,
) -> Event {
    let wrong = bytes.byte() == 1;
    match to {
        Next::Quiet => Event::Quiet,
        Next::Log => Event::Logged,
        Next::Program(..) => Event::Program,
        Next::Sleep(nap) => {
            assert!(real, "only if the clock is real");
            *moved = moved.plus(nap);
            Event::Slept
        }
        Next::World(WorldCommand::TimeBy { .. }) if real => {
            Event::World(Err(WorldProblem::ClockIsReal))
        }
        Next::World(WorldCommand::TimeBy { .. } | WorldCommand::TimeTo { .. }) if wrong => {
            Event::World(Err(WorldProblem::NoSuchTime))
        }
        Next::World(WorldCommand::TimeBy { by }) => {
            *now = Millis(0);
            time(bytes, by, now, moved)
        }
        Next::World(WorldCommand::TimeTo { at }) => time(bytes, at, now, moved),
        Next::World(_) if wrong => Event::World(Err(WorldProblem::NoCall)),
        Next::World(command) => Event::World(Ok(world_done(bytes, &command))),
        Next::Screen(_, command) => Event::Screen(match command {
            _ if wrong => Err(ScreenProblem::NoField),
            ScreenCommand::Tree { style } => Ok(ScreenDone::Tree(some_tree(bytes, style))),
            ScreenCommand::Rules => Ok(ScreenDone::Rules(if bytes.yes() {
                Vec::new()
            } else {
                Vec::from([BrokenRule {
                    rule: "finger".into(),
                    who: "x".into(),
                    what: "is too small".into(),
                }])
            })),
            ScreenCommand::Tap(target) => Ok(ScreenDone::Tapped {
                label: bytes.yes().then(|| match target {
                    Target::Label(label) | Target::WithRole { label, .. } => label,
                    Target::At { .. } => "x".into(),
                }),
                x: 0,
                y: 0,
            }),
            ScreenCommand::Screenshot { file } => Ok(ScreenDone::Screenshot(Screenshot {
                file,
                width: 1,
                height: 1,
            })),
            ScreenCommand::Type { text } => Ok(ScreenDone::Typed {
                into: "x".into(),
                value: text,
            }),
            ScreenCommand::Press(key) => Ok(ScreenDone::Pressed { key, on: None }),
            ScreenCommand::Watch => Ok(ScreenDone::Watching),
        }),
        Next::End(_) => Event::Quiet,
    }
}

/// What an honest world says to a command that doesn't move the time.
fn world_done(bytes: &mut Bytes<'_>, command: &WorldCommand) -> WorldDone {
    let from = String::from("Mum");
    match command {
        WorldCommand::CallFrom { .. } => WorldDone::Calling {
            call: CallId(1),
            from,
        },
        WorldCommand::TextFrom { .. } => WorldDone::TextWaits { from },
        WorldCommand::OtherSide { .. } => WorldDone::Call {
            call: CallId(1),
            with: from,
            state: CallState::RingingHere,
        },
        WorldCommand::Battery { .. } | WorldCommand::Charging { .. } => {
            WorldDone::Battery(Battery::choose(bytes))
        }
        WorldCommand::Network(_) => WorldDone::Network(Network::choose(bytes)),
        WorldCommand::SetClock(_) => WorldDone::Clock(WallTime::choose(bytes)),
        WorldCommand::TimeSkip { by } => WorldDone::Time {
            at: *by,
            target: *by,
            clock: WallTime::choose(bytes),
        },
        WorldCommand::Device { device, here } => WorldDone::Device {
            device: *device,
            here: *here,
        },
        WorldCommand::Situation | WorldCommand::Watch => WorldDone::Situation(situation(bytes)),
        // The others are asked for elsewhere.
        _ => WorldDone::Faults(Vec::new()),
    }
}

/// An honest world, in which something is due at any moment, also several times at the same one.
fn time(bytes: &mut Bytes<'_>, target: Millis, now: &mut Millis, moved: &mut Millis) -> Event {
    let before = *now;
    *now = if bytes.yes() {
        target
    } else {
        target.min(now.plus(Millis(bytes.byte().into())))
    };
    *moved = moved.plus(now.since(before));
    Event::World(Ok(WorldDone::Time {
        at: *now,
        target,
        clock: WallTime::choose(bytes),
    }))
}

fn situation(bytes: &mut Bytes<'_>) -> Situation {
    Situation {
        at: Millis(bytes.byte().into()),
        mode: if bytes.yes() {
            sim_api::ClockMode::Real
        } else {
            sim_api::ClockMode::Manual
        },
        clock: WallTime::choose(bytes),
        battery: device_api::Battery::choose(bytes),
        network: Network::choose(bytes),
        missing: Vec::from([Device::choose(bytes)]),
        calls: Vec::new(),
        texts_waiting: bytes.below(2).into(),
        texts_sent: Vec::new(),
        faults: Vec::new(),
        phones: 1,
        people: Vec::new(),
    }
}

fn record(bytes: &mut Bytes<'_>) {
    let situation = situation(bytes);
    let start = situation.at;
    let (mut recorder, mut lines) = Recorder::new(&situation);
    let mut at = start;
    let mut typed = String::new();
    let (mut expected, mut skipped) = (0, Millis(0));
    while !bytes.is_empty() {
        at = at.plus(Millis(bytes.byte().into()));
        lines.extend(match bytes.below(6) {
            4 => {
                expected += 2;
                let mut lines = recorder.gone(Program::Screen);
                lines.extend(recorder.screen_back());
                lines
            }
            0 => {
                let text = some_text(bytes);
                typed.push_str(&text);
                recorder.screen(&ScreenReport::Typed { text }, Some(at))
            }
            1 => {
                let mut label = some_text(bytes);
                if bytes.below(4) == 0 {
                    // Nobody can tap that again.
                    label.clear();
                } else {
                    expected += 1;
                }
                let target = Target::Label(label);
                recorder.screen(&ScreenReport::Tapped(target), Some(at))
            }
            2 => {
                expected += 1;
                recorder.screen(&ScreenReport::Pressed(some_key(bytes)), Some(at))
            }
            3 => {
                let came = at;
                let by = Millis(bytes.byte().into());
                at = at.plus(by);
                let skips = bytes.yes();
                let (target, command) = if skips {
                    skipped = skipped.plus(by);
                    (at, WorldCommand::TimeSkip { by })
                } else {
                    let target = at.plus(Millis(bytes.below(3).into()));
                    (target, WorldCommand::TimeTo { at: target })
                };
                recorder.world(&WorldReport::Did {
                    at: came,
                    command,
                    done: WorldDone::Time {
                        at,
                        target,
                        clock: situation.clock,
                    },
                })
            }
            _ => {
                expected += 1;
                recorder.world(&WorldReport::Did {
                    at,
                    command: WorldCommand::CallFrom {
                        who: some_who(bytes),
                    },
                    done: WorldDone::Faults(Vec::new()),
                })
            }
        });
    }
    lines.extend(recorder.finish(Some(at)));
    let lines = read(&lines.join("\n")).expect("a recording can be read");
    let (mut time, mut again, mut others) = (start, String::new(), 0);
    let mut skips = Millis(0);
    for line in lines {
        match line.command {
            Command::World(WorldCommand::TimeBy { by }) => time = time.plus(by),
            Command::World(WorldCommand::TimeSkip { by }) => {
                time = time.plus(by);
                skips = skips.plus(by);
            }
            Command::Screen(_, Act::Type { text }) => again.push_str(&text),
            Command::Screen(_, Act::Tap(_) | Act::Press(_))
            | Command::Program(..)
            | Command::World(WorldCommand::CallFrom { .. }) => {
                others += 1;
            }
            _ => {}
        }
    }
    assert_eq!((time, again, others), (at, typed, expected));
    assert_eq!(skips, skipped, "what was skipped is skipped again");
}

/// The programs come and go, and the recorder hears of it. Often it also hears what nobody could have said at that moment.
fn come_and_go(bytes: &mut Bytes<'_>) {
    let mut recording = Recording::new();
    let mut now = situation(bytes);
    now.phones = 0;
    let real = now.mode == sim_api::ClockMode::Real;
    let (mut laptop, mut world, mut screen) = (Millis(0), false, false);
    while !bytes.is_empty() {
        let past = Millis(bytes.byte().into());
        laptop = laptop.plus(past);
        if real {
            now.at = now.at.plus(past);
        }
        let heard = match bytes.below(12) {
            0 => Heard::WorldOpened,
            1 => Heard::ScreenOpened,
            2 | 3 => {
                // A world that is new begins anew.
                if !world {
                    now.at = Millis(bytes.byte().into());
                    now.phones = 0;
                }
                world = true;
                Heard::WorldAnswered(Ok(WorldDone::Situation(now.clone())))
            }
            4 | 5 => {
                screen = true;
                Heard::ScreenAnswered(Ok(ScreenDone::Watching))
            }
            6 => {
                world = false;
                Heard::WorldClosed
            }
            7 => {
                screen = false;
                Heard::ScreenClosed
            }
            8 => {
                now.phones = bytes.below(2).into();
                Heard::WorldReported(WorldReport::Situation(now.clone()))
            }
            9 => {
                let came = now.at;
                now.at = now.at.plus(Millis(bytes.byte().into()));
                Heard::WorldReported(WorldReport::Did {
                    at: came,
                    command: WorldCommand::TimeTo { at: now.at },
                    done: WorldDone::Time {
                        at: now.at,
                        target: now.at,
                        clock: now.clock,
                    },
                })
            }
            10 => Heard::ScreenReported(ScreenReport::Pressed(some_key(bytes))),
            _ => Heard::ScreenReported(ScreenReport::Typed {
                text: some_text(bytes),
            }),
        };
        let was_ready = recording.is_ready();
        let asks = matches!(heard, Heard::WorldOpened | Heard::ScreenOpened);
        let todo = recording.step(laptop, heard);
        let todo = todo.expect("nobody has refused");
        assert_eq!(todo == Some(ToDo::Watch), asks);
        assert!(todo != Some(ToDo::Write) || recording.is_ready());
        assert!(recording.is_ready() || !was_ready);
        assert_eq!(recording.is_ready(), was_ready || world && screen);
        // It could end at any moment.
        let end = bytes.yes().then_some(laptop);
        can_be_played(&recording.text(end), world, screen);
    }
}

/// Nothing is said to a program that is gone, none is killed twice, and at the end the same ones run.
fn can_be_played(text: &str, world: bool, screen: bool) {
    let lines = read(text).expect("a recording can be read");
    let heard_of_world = !lines.is_empty();
    let (mut world_runs, mut phone_runs, mut screen_runs) = (true, true, true);
    for line in &lines {
        let command = &line.command;
        match command {
            Command::Program(deed, program) => {
                let runs = match program {
                    Program::World => &mut world_runs,
                    Program::Phone => &mut phone_runs,
                    Program::Screen => &mut screen_runs,
                    Program::Controls => panic!("nobody has told of the controls: {text}"),
                };
                assert_eq!(*runs, *deed == Deed::Kill, "{command} in {text}");
                *runs = *deed == Deed::Restart;
            }
            Command::World(_) => assert!(world_runs, "{command} in {text}"),
            Command::Screen(..) => assert!(screen_runs, "{command} in {text}"),
            _ => panic!("nobody has done {command}: {text}"),
        }
    }
    if heard_of_world {
        assert_eq!(world_runs, world, "{text}");
        // One that has come before the world was heard of isn't missed if it goes.
        assert!(screen_runs || !screen, "{text}");
    }
}
