//! What must hold whatever the phone shows and whatever is done to the screen.
use crate::TestScreen;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{
    Battery, CallId, Choose, Device, Direction, EndReason, Error, MAX_TEXT, Network, PhoneNumber,
    Sender, WallTime,
};
use phone_api::{
    Action as Did, Ask, Contact, Devices, EndedCall, Message, MessageId, MessageState, Power,
    Presence, Problem, ProblemId, Refused, ShownCall, ShownState, Snapshot, Thread, Who, Why,
};
use screen_program::{Event, Program, Reply};
use sim_api::{ScreenCommand, ScreenProblem, Target};
use ui::{Input, Key, Role, Screen, Theme, Ui};
use wire::chance::Bytes;

/// Random snapshots, answers, taps, text and keys, on both sizes and in both themes. Asserted after each of them:
/// - no rule for every screen is broken
/// - a screen that is off is black, and is off only when the phone is
/// - what is asked of the phone is possible with the snapshot on the screen
/// - what ends a call is in the left half, and what answers, holds or resumes one in the right
/// - every call can be ended with one tap, whatever else is going on
pub fn fuzz(data: &[u8]) {
    fuzz_with(Ui::new(), data);
}

/// The same with a [`Ui`] that was used before. Much faster, as the font is read only once. Gives it back.
pub fn fuzz_with(ui: Ui, data: &[u8]) -> Ui {
    let mut bytes = Bytes::new(data);
    let bytes = &mut bytes;
    let size = if bytes.yes() {
        Screen::A30
    } else {
        Screen::MODERN
    };
    let theme = if bytes.yes() {
        Theme::LIGHT
    } else {
        Theme::DARK
    };
    let mut program = Program::new(ui, TestScreen::default(), size.theme(theme));
    check(&program);
    let mut asked = Vec::new();
    while !bytes.is_empty() {
        let new = match bytes.below(12) {
            0..=2 => {
                let snapshot = choose_snapshot(bytes);
                let asked = program.step(Event::Reported(snapshot));
                end_calls(&mut program);
                asked
            }
            3 if bytes.below(8) == 0 => {
                asked.clear();
                let nothing = program.step(Event::Lost);
                assert_eq!(nothing, [], "nobody is there to be asked");
                Vec::new()
            }
            3 | 4 if !asked.is_empty() => {
                let place = usize::from(bytes.byte()) % asked.len();
                let request = asked.remove(place);
                if bytes.below(8) == 0 {
                    let asked = program.step(Event::Unanswered { request });
                    assert_eq!(asked, [], "it isn't tried again by itself");
                    continue;
                }
                let answer = match bytes.below(4) {
                    0 => Err(choose_refused(bytes)),
                    _ => Ok(()),
                };
                program.step(Event::Answered { request, answer })
            }
            3..=5 => program.input(Input::Text(choose_words(bytes))).requests,
            6 => {
                let keys = [Key::Enter, Key::Backspace, Key::Tab, Key::BackTab];
                let key = *bytes.pick(&keys).unwrap_or(&Key::Escape);
                program.input(Input::Key(key)).requests
            }
            7 if bytes.below(4) == 0 => {
                let press = ScreenCommand::Press(sim_api::Key::Power);
                let possible = shown(&program).map(|shown| shown.power);
                if possible.is_none() {
                    let (reply, outcome) = program.command(press);
                    assert_eq!(reply, Reply::Say(Err(ScreenProblem::NoConnection)));
                    assert!(outcome.requests.is_empty() && outcome.report.is_none());
                    continue;
                }
                let power = command(&mut program, press);
                match (possible, &power[..]) {
                    (_, []) | (Some(Power::On), [Ask::TurnOff]) => {}
                    (Some(Power::Off), [Ask::TurnOn]) => {}
                    wrong => panic!("the power button did this: {wrong:?}"),
                }
                power
            }
            _ => tap_something(&mut program, bytes),
        };
        for ask in &new {
            let shown = shown(&program).expect("only with a connection");
            assert!(is_possible(shown, ask), "{ask:?} with {shown:?}");
        }
        asked.extend(new);
        check(&program);
    }
    program.into_ui()
}

fn shown(program: &Program<TestScreen>) -> Option<&Snapshot> {
    program.app().shown.as_ref()
}

fn command(program: &mut Program<TestScreen>, command: ScreenCommand) -> Vec<Ask> {
    let (reply, outcome) = program.command(command);
    if let Reply::Say(Err(why)) = reply {
        panic!("{why}\n{}", program.frame().tree(false));
    }
    outcome.requests
}

fn check(program: &Program<TestScreen>) {
    let broken = program.frame().violations();
    assert!(
        broken.is_empty(),
        "{broken:?}\n{}\n{:?}",
        program.frame().tree(false),
        program.app()
    );
    let tree = program.frame().tree(false);
    let off = shown(program).is_some_and(|shown| shown.power == Power::Off);
    assert_eq!(tree.on, !off);
    assert!(tree.on || tree.root.children.is_empty());
    let middle = tree.width / 2;
    for (_, node) in tree.nodes() {
        let (left, right) = (node.rect.x, node.rect.x + node.rect.width.cast_signed());
        if [Role::Button, Role::TextField].contains(&node.role) {
            let starts = |words: &[&str]| words.iter().any(|word| node.label.starts_with(word));
            if starts(&["Hang up", "Refuse"]) {
                assert!(right <= middle.cast_signed(), "{node:?}");
            } else if starts(&["Answer", "Hold", "Resume"]) {
                assert!(left >= middle.cast_signed(), "{node:?}");
            }
        }
    }
}

/// The labels of everything that can be tapped. A tap by label fails if two are the same.
fn buttons(program: &Program<TestScreen>) -> Vec<String> {
    let tree = program.frame().tree(false);
    let nodes = tree.nodes().into_iter().map(|(_, node)| node);
    let can =
        nodes.filter(|node| matches!(node.role, Role::Button | Role::TextField) && node.enabled);
    can.map(|node| node.label.clone()).collect()
}

fn tap(program: &mut Program<TestScreen>, label: &str) -> Vec<Ask> {
    command(program, ScreenCommand::Tap(Target::Label(label.into())))
}

fn tap_something(program: &mut Program<TestScreen>, bytes: &mut Bytes<'_>) -> Vec<Ask> {
    let buttons = buttons(program);
    match bytes.pick(&buttons) {
        Some(label) => tap(program, label),
        None => Vec::new(),
    }
}

/// Every call has its own button that ends it. What was asked already isn't asked again, so each is answered at once.
fn end_calls(program: &mut Program<TestScreen>) {
    let on = shown(program).filter(|shown| shown.power == Power::On);
    let calls: BTreeSet<CallId> = on
        .iter()
        .flat_map(|shown| &shown.calls)
        .map(|call| call.id)
        .collect();
    let mut ended = BTreeSet::new();
    for label in buttons(program) {
        if !label.starts_with("Hang up") && !label.starts_with("Refuse") {
            continue;
        }
        for request in tap(program, &label) {
            let Ask::HangUp { call } = request else {
                panic!("{label} did {request:?}");
            };
            assert!(ended.insert(call), "two buttons for {call}");
            let answer = Ok(());
            program.step(Event::Answered { request, answer });
        }
    }
    let waiting = program.app().waiting.iter();
    let before = waiting.filter_map(|ask| match ask {
        Ask::HangUp { call } => Some(*call),
        _ => None,
    });
    ended.extend(before.filter(|call| calls.contains(call)));
    assert_eq!(ended, calls, "every call can be ended");
}

/// Worked out anew, and not with `can`.
fn is_possible(shown: &Snapshot, ask: &Ask) -> bool {
    let here = |device| shown.devices.get(device) == Presence::Here;
    let count = |like: fn(&ShownState) -> bool| {
        let calls = shown.calls.iter();
        calls.filter(|call| like(&call.state)).count()
    };
    let active = count(|state| matches!(state, ShownState::Active { .. }));
    let held = count(|state| matches!(state, ShownState::OnHold { .. }));
    let rings = count(|state| matches!(state, ShownState::RingingHere));
    let out = shown.calls.len() - active - held - rings;
    let state = |id: &CallId| {
        let mut calls = shown.calls.iter();
        calls.find(|call| call.id == *id).map(|call| call.state)
    };
    let on = shown.power == Power::On;
    match ask {
        Ask::TurnOn => !on,
        _ if !on => false,
        Ask::TurnOff => true,
        Ask::Dial { .. } => {
            here(Device::Calls) && out == 0 && rings == 0 && (active == 0 || held == 0)
        }
        Ask::Answer { call } => {
            state(call) == Some(ShownState::RingingHere) && out == 0 && (active == 0 || held == 0)
        }
        Ask::HangUp { call } => state(call).is_some(),
        Ask::Hold { call } => {
            matches!(state(call), Some(ShownState::Active { .. })) && rings == 0 && held == 0
        }
        Ask::Resume { call } => {
            matches!(state(call), Some(ShownState::OnHold { .. })) && rings == 0 && out == 0
        }
        Ask::Tone { call, .. } => matches!(state(call), Some(ShownState::Active { .. })),
        Ask::SendText { body, .. } => {
            here(Device::Texts) && (1..=MAX_TEXT).contains(&body.chars().count())
        }
        Ask::SendAgain { message } => {
            let mut all = shown.threads.iter().flat_map(|thread| &thread.messages);
            let found = all.find(|one| one.id == *message);
            let again = [MessageState::Failed, MessageState::Unknown];
            here(Device::Texts) && found.is_some_and(|one| again.contains(&one.state))
        }
        Ask::MarkRead { with } => shown.threads.iter().any(|thread| thread.with == *with),
        Ask::DismissEnded { call } => shown.last_ended.as_ref().map(|one| one.id) == Some(*call),
        Ask::DismissProblem { problem } => shown.problems.iter().any(|one| one.id == *problem),
    }
}

const NAMES: [&str; 9] = [
    "Mum",
    "Mum",
    "Jānis",
    "",
    " ",
    "Mum +1",
    "Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch ab",
    "A name that is as long as the phone lets any name be, truly.",
    "👩‍👩‍👧 \u{202e}x\n",
];

fn choose_words(bytes: &mut Bytes<'_>) -> String {
    match bytes.below(8) {
        0 => "š".repeat(MAX_TEXT + 1),
        1 => "+371 2000-0000".into(),
        2 => "9".repeat(90),
        3 => "x y\n".repeat(60),
        _ => String::from(*bytes.pick(&NAMES).unwrap_or(&"a")),
    }
}

fn choose_number(bytes: &mut Bytes<'_>) -> PhoneNumber {
    // Few, so that they meet.
    let few = ["+1", "1", "112"].map(PhoneNumber::new);
    match bytes.pick(&few) {
        Some(Ok(number)) if bytes.below(4) > 0 => number.clone(),
        _ if bytes.yes() => PhoneNumber::new(&"8".repeat(80)).expect("80 are allowed"),
        _ => PhoneNumber::choose(bytes),
    }
}

fn choose_name(bytes: &mut Bytes<'_>) -> Option<String> {
    let name = bytes.pick(&NAMES).copied();
    name.filter(|_| bytes.below(4) > 0).map(Into::into)
}

fn choose_who(bytes: &mut Bytes<'_>) -> Who {
    Who {
        name: choose_name(bytes),
        number: (bytes.below(4) > 0).then(|| choose_number(bytes)),
    }
}

fn choose_sender(bytes: &mut Bytes<'_>) -> Sender {
    if bytes.below(4) == 0 {
        Sender::Name(choose_name(bytes).unwrap_or_default())
    } else {
        Sender::Number(choose_number(bytes))
    }
}

fn choose_seconds(bytes: &mut Bytes<'_>) -> u64 {
    match bytes.below(8) {
        0 => bytes.number(),
        _ => u64::from(bytes.byte()) * 30,
    }
}

fn choose_direction(bytes: &mut Bytes<'_>) -> Direction {
    if bytes.yes() {
        Direction::In
    } else {
        Direction::Out
    }
}

fn choose_calls(bytes: &mut Bytes<'_>) -> Vec<ShownCall> {
    let count = [0, 0, 0, 1, 1, 1, 2, 2, 3, 6];
    let count = *bytes.pick(&count).unwrap_or(&0);
    let mut active = false;
    let calls = (0..count).map(|n| {
        let seconds = choose_seconds(bytes);
        let state = match bytes.below(5) {
            0 => ShownState::Starting,
            1 => ShownState::RingingThere,
            2 => ShownState::RingingHere,
            // The phone promises that there is at most one.
            3 if !active => {
                active = true;
                ShownState::Active { seconds }
            }
            _ => ShownState::OnHold { seconds },
        };
        ShownCall {
            id: CallId(n),
            who: choose_who(bytes),
            direction: choose_direction(bytes),
            state,
        }
    });
    calls.collect()
}

fn choose_threads(bytes: &mut Bytes<'_>) -> Vec<Thread> {
    let mut with = BTreeSet::new();
    let mut id = 0;
    let count = bytes.below(4);
    let threads = (0..count).filter_map(|_| {
        let sender = choose_sender(bytes);
        let name = choose_name(bytes);
        let messages = (0..1 + bytes.below(4)).map(|_| {
            id += 1;
            let states = [
                MessageState::Received,
                MessageState::Sending,
                MessageState::Sent,
                MessageState::Delivered,
                MessageState::Failed,
            ];
            Message {
                id: MessageId(id),
                body: choose_words(bytes),
                time: bytes.yes().then(|| WallTime::choose(bytes).local()),
                state: *bytes.pick(&states).unwrap_or(&MessageState::Unknown),
            }
        });
        let messages = messages.collect();
        with.insert(sender.clone()).then(|| Thread {
            with: sender,
            name,
            unread: u32::from(bytes.below(3)),
            messages,
            has_more: bytes.yes(),
        })
    });
    threads.collect()
}

fn choose_snapshot(bytes: &mut Bytes<'_>) -> Snapshot {
    let mut devices = Devices::all(Presence::Here);
    for device in Device::ALL {
        let absent = [Presence::Asking, Presence::Missing, Presence::Gone];
        if let Some(presence) = bytes.pick(&absent).filter(|_| bytes.below(4) == 0) {
            devices.set(device, *presence);
        }
    }
    let mut seen = BTreeSet::new();
    let contacts = (0..bytes.below(6)).map(|_| Contact {
        name: choose_name(bytes).unwrap_or_default(),
        number: choose_number(bytes),
    });
    let contacts: Vec<Contact> = contacts.collect();
    let reasons = EndReason::ALL;
    Snapshot {
        power: if bytes.below(8) == 1 {
            Power::Off
        } else {
            Power::On
        },
        clock: (bytes.below(4) > 0).then(|| WallTime::choose(bytes).local()),
        battery: (bytes.below(4) > 0).then(|| Battery::choose(bytes)),
        network: (bytes.below(4) > 0).then(|| Network::choose(bytes)),
        devices,
        calls: choose_calls(bytes),
        last_ended: (bytes.below(4) == 1).then(|| EndedCall {
            id: CallId(u64::from(bytes.byte())),
            who: choose_who(bytes),
            direction: choose_direction(bytes),
            reason: bytes.pick(&reasons).copied().filter(|_| bytes.yes()),
            seconds: bytes.yes().then(|| choose_seconds(bytes)),
        }),
        threads: choose_threads(bytes),
        contacts: contacts
            .into_iter()
            .filter(|contact| seen.insert(contact.number.clone()))
            .collect(),
        problems: (0..bytes.below(3))
            .map(|n| choose_problem(bytes, n))
            .collect(),
    }
}

fn choose_problem(bytes: &mut Bytes<'_>, n: u8) -> Problem {
    let actions = [
        Did::Dial,
        Did::Answer,
        Did::HangUp,
        Did::Hold,
        Did::Resume,
        Did::Tone,
        Did::SendText,
    ];
    let reasons = [
        Why::Device(Error::Missing),
        Why::Device(Error::BadText),
        Why::Device(Error::TooManyCalls),
        Why::NoAnswer,
        Why::Gone,
    ];
    Problem {
        id: ProblemId(u64::from(n)),
        action: *bytes.pick(&actions).unwrap_or(&Did::Store),
        why: *bytes.pick(&reasons).unwrap_or(&Why::Disk),
    }
}

fn choose_refused(bytes: &mut Bytes<'_>) -> Refused {
    let all = [
        Refused::Off,
        Refused::Unknown,
        Refused::NotNow,
        Refused::BadText,
    ];
    match bytes.pick(&all) {
        Some(refused) if bytes.yes() => *refused,
        _ => Refused::NoDevice(Device::choose(bytes)),
    }
}
