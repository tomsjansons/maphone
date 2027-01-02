//! Each page from made-up snapshots: what it says, and what it asks of the phone.
#![allow(clippy::cloned_ref_to_slice_refs)] // `[ask.clone()]` reads better.
mod common;
use common::*;
use device_api::*;
use phone_api::*;
use scenario::{Act, Command};
use screen_program::{App, Event};
use sim_api::{ScreenCommand, ScreenDone, ScreenProblem, Target};
use ui::{Input, Role, Screen, Theme};

const MUM_CALL: CallId = CallId(1);

fn mum(state: ShownState) -> Snapshot {
    calling([call(1, "Mum", MUM, state)])
}

#[test]
fn home_shows_people_texts_and_the_status() {
    let mut test = Test::new(some_texts());
    test.sees(&["09:30", "4G 75 %", "80 %"]);
    test.sees(&["Texts", "Texts with Dad", "1 unread text", "Labi"]);
    test.sees(&[
        "Contacts", "Anna", "Jānis", "Call Mum", "Text Mum", "Dialer",
    ]);
    let dial = Ask::Dial {
        number: number(MUM),
    };
    assert_eq!(test.tap("Call Mum"), [dial.clone()]);
    // Tapped twice before the phone could answer.
    assert_eq!(test.tap("Call Mum"), []);
    test.answer(dial.clone(), Err(Refused::NotNow));
    test.sees(&["Calling didn't work: that isn't possible now"]);
    test.tap("Dismiss");
    assert!(!test.has("Dismiss"));
    assert_eq!(test.tap("Call Mum"), [dial]);
}

#[test]
fn nobody_and_nothing() {
    let test = Test::new(Snapshot {
        contacts: vec![],
        ..quiet()
    });
    test.sees(&["No texts yet", "No contacts"]);
}

#[test]
fn people_with_the_same_name_can_be_told_apart() {
    let contact = |n: &str| Contact {
        name: "Mum".into(),
        number: number(n),
    };
    let mut test = Test::new(Snapshot {
        contacts: vec![contact("1"), contact("2")],
        ..quiet()
    });
    test.sees(&["Call Mum", "Call Mum 2"]);
    let number = number("2");
    assert_eq!(test.tap("Call Mum 2"), [Ask::Dial { number }]);
}

#[test]
fn the_dialer() {
    let mut test = Test::new(quiet());
    test.tap("Dialer");
    assert!(!test.enabled("Call") && !test.enabled("Text"));
    for key in ["+", "3", "7", "1", "*", "0", "#", "+"] {
        test.tap(key);
    }
    let typed = |test: &Test| test.node("Number", Role::TextField).value.unwrap();
    assert_eq!(typed(&test), "+371*0#");
    for _ in 0..4 {
        test.tap("Delete");
    }
    assert_eq!(typed(&test), "+37");
    test.tap("Number");
    let text = "1 2000-0000 x".into();
    let (done, _) = test.command(ScreenCommand::Type { text }).unwrap();
    let (into, value) = ("Number".into(), "+37120000000".into());
    assert_eq!(done, ScreenDone::Typed { into, value });
    let dial = Ask::Dial {
        number: number("+37120000000"),
    };
    assert_eq!(test.press(sim_api::Key::Enter), [dial.clone()]);
    test.answer(dial, Ok(()));
    test.sees(&["Contacts"]);

    test.tap("Dialer");
    assert_eq!(typed(&test), "");
    test.tap("5");
    test.tap("Text");
    test.sees(&["5", "No texts yet", "Message"]);
    test.tap("Back");
    test.sees(&["Contacts"]);
}

#[test]
fn a_call_comes_in() {
    let mut test = Test::new(mum(ShownState::RingingHere));
    test.sees(&["Mum", MUM, "Ringing here", "Refuse", "Answer"]);
    assert!(!test.has("Contacts"));
    let call = MUM_CALL;
    assert_eq!(test.tap("Answer"), [Ask::Answer { call }]);
    assert_eq!(test.tap("Refuse"), [Ask::HangUp { call }]);
    let hidden = ShownCall {
        who: Who {
            name: None,
            number: None,
        },
        ..common::call(2, "", "1", ShownState::RingingHere)
    };
    test.show(calling([hidden]));
    test.sees(&["Hidden number"]);
}

#[test]
fn a_call_goes_out_and_is_talked_in() {
    let mut test = Test::new(mum(ShownState::Starting));
    test.sees(&["Mum", "Calling", "Hang up"]);
    test.show(mum(ShownState::RingingThere));
    test.sees(&["Ringing there", "Hang up"]);
    for (seconds, shown) in [
        (0, "00:00"),
        (10, "00:10"),
        (3599, "59:59"),
        (3600, "1:00:00"),
        (u64::MAX, "5124095576030431:00:15"),
    ] {
        test.show(mum(ShownState::Active { seconds }));
        test.sees(&["Active", shown]);
    }
    let call = MUM_CALL;
    assert_eq!(test.tap("Hold"), [Ask::Hold { call }]);
    assert_eq!(test.tap("Hang up"), [Ask::HangUp { call }]);

    test.tap("Keys");
    let tone = |key| Ask::Tone {
        call,
        tone: device_api::Tone::new(key).unwrap(),
    };
    for (label, key) in [("5", '5'), ("5", '5'), ("#", '#')] {
        assert_eq!(test.tap(label), [tone(key)]);
    }
    test.tap("Hide keys");
    assert!(!test.has("5"));

    test.tap("Keys");
    test.show(mum(ShownState::OnHold { seconds: 10 }));
    test.sees(&["On hold", "00:10", "Resume", "Hang up"]);
    assert!(!test.has("5"), "nobody would hear the tones");
    assert_eq!(test.tap("Resume"), [Ask::Resume { call }]);
}

#[test]
fn a_second_call_waits() {
    let mut test = Test::new(two_calls());
    let (anna, mum) = (CallId(1), CallId(2));
    test.sees(&["Anna", "01:15", "Active", "Mum", "Waiting"]);
    assert!(!test.enabled("Hold"), "the phone would refuse it");
    assert_eq!(test.tap("Answer"), [Ask::Answer { call: mum }]);
    assert_eq!(test.tap("Refuse"), [Ask::HangUp { call: mum }]);
    test.answer(Ask::HangUp { call: mum }, Ok(()));
    assert_eq!(test.tap("Hang up"), [Ask::HangUp { call: anna }]);

    test.show(calling([
        call(1, "Anna", ANNA, ShownState::OnHold { seconds: 75 }),
        call(2, "Mum", MUM, ShownState::Active { seconds: 1 }),
    ]));
    assert_eq!(test.tap("Resume"), [Ask::Resume { call: anna }]);
    assert_eq!(test.tap("Hang up Mum"), [Ask::HangUp { call: mum }]);
    assert!(!test.enabled("Hold"), "only one can be on hold");

    // A call that rings there can't be put on hold, so Mum can't be answered.
    test.show(calling([
        call(3, "Anna", ANNA, ShownState::RingingThere),
        call(4, "Mum", MUM, ShownState::RingingHere),
    ]));
    assert!(!test.enabled("Answer") && test.enabled("Refuse") && test.enabled("Hang up"));
}

/// Each button that can be seen with its place.
fn buttons(test: &Test) -> Vec<(String, sim_api::Rect)> {
    let tree = test.0.frame().tree(false);
    let nodes = tree.nodes().into_iter().map(|(_, node)| node);
    let buttons = nodes.filter(|node| node.role == Role::Button);
    buttons
        .map(|node| (node.label.clone(), node.rect))
        .collect()
}

const STATES: [ShownState; 5] = [
    ShownState::Starting,
    ShownState::RingingThere,
    ShownState::RingingHere,
    ShownState::Active { seconds: 75 },
    ShownState::OnHold { seconds: 75 },
];

#[test]
fn a_new_call_moves_no_button() {
    for state in STATES {
        let anna = call(1, "Anna", ANNA, state);
        let mut test = Test::new(calling([anna.clone()]));
        if matches!(state, ShownState::Active { .. }) {
            test.tap("Keys");
        }
        let before = buttons(&test);
        test.show(calling([
            anna,
            call(2, "Mum", MUM, ShownState::RingingHere),
        ]));
        let after = buttons(&test);
        // Their labels may have a name now.
        for ((label, place), (now, same)) in before.iter().zip(&after) {
            assert!(now.starts_with(label), "{label} became {now}");
            assert_eq!(place, same, "{label}");
        }
        let bottom = |rect: &sim_api::Rect| rect.y + rect.height as i32;
        let lowest = before.iter().map(|(_, rect)| bottom(rect)).max().unwrap();
        for (label, rect) in &after[before.len()..] {
            assert!(rect.y >= lowest, "{label}");
        }
    }
}

/// When the call above ends, the one below moves up. Wherever it comes to lie, nothing that ends a call may be where something
/// else was, and the other way round.
#[test]
fn a_call_that_moves_up_never_turns_a_tap_into_the_opposite() {
    for screen in [Screen::A30, Screen::MODERN] {
        let middle = screen.width as i32 / 2;
        for state in STATES {
            let test = Test::on(screen, calling([call(1, "Anna", ANNA, state)]));
            let buttons = buttons(&test);
            assert!(!buttons.is_empty());
            for (label, rect) in buttons {
                if ["Hang up", "Refuse"].contains(&label.as_str()) {
                    assert!(rect.x + rect.width as i32 <= middle, "{label} {state:?}");
                } else {
                    assert!(rect.x >= middle, "{label} {state:?}");
                }
            }
        }
    }
}

#[test]
fn a_call_ended() {
    for (reason, words) in EndReason::ALL.into_iter().zip([
        "Hung up here",
        "Hung up there",
        "Busy",
        "No answer",
        "Refused",
        "No network",
        "Failed",
        "Line lost",
    ]) {
        Test::new(ended(Some(reason), None)).sees(&["Call ended", "Mum", words]);
    }
    let mut test = Test::new(ended(Some(EndReason::HungUpThere), Some(10)));
    test.sees(&["00:10"]);
    assert!(!test.has("Missed call"));
    let close = Ask::DismissEnded { call: MUM_CALL };
    assert_eq!(test.tap("Close"), [close]);
    test.show(ended(Some(EndReason::HungUpThere), None));
    test.sees(&["Missed call"]);
    test.show(ended(None, Some(1)));
    test.sees(&["Reason unknown"]);

    // One of two calls. The other goes on.
    let ended = ended(Some(EndReason::HungUpThere), Some(1)).last_ended;
    test.show(Snapshot {
        last_ended: ended,
        ..calling([call(2, "Anna", ANNA, ShownState::OnHold { seconds: 5 })])
    });
    test.sees(&["Anna", "Resume", "Last call, Mum: Hung up there"]);
    assert!(!test.has("Call ended"));
}

#[test]
fn a_text_is_written_and_sent() {
    let mut test = Test::new(some_texts());
    let with = Sender::Number(number(DAD));
    assert_eq!(test.tap("Texts with Dad"), [Ask::MarkRead { with }]);
    test.sees(&["Dad", "Kad būsi mājās?", "Received", "2027-01-04 09:21"]);
    test.sees(&["Delivered", "Failed"]);
    let message = MessageId(4);
    assert_eq!(test.tap("Send again"), [Ask::SendAgain { message }]);

    assert!(!test.enabled("Send"));
    test.tap("Message");
    test.type_text("On my ");
    test.type_text("way");
    let send = Ask::SendText {
        to: number(DAD),
        body: "On my way".into(),
    };
    assert_eq!(test.tap("Send"), [send.clone()]);
    assert_eq!(test.tap("Send"), [], "not twice");
    let value = |test: &Test| test.node("Message", Role::TextField).value.unwrap();
    test.answer(send.clone(), Err(Refused::NoDevice(Device::Texts)));
    test.sees(&["Sending the text didn't work: the phone has no texts now"]);
    assert_eq!(value(&test), "On my way", "nothing typed is lost");
    assert_eq!(test.press(sim_api::Key::Enter), [send.clone()]);
    test.answer(send, Ok(()));
    assert_eq!(value(&test), "");

    // No longer than a text can be.
    test.type_text(&"š".repeat(2000));
    assert_eq!(value(&test).chars().count(), MAX_TEXT);
}

#[test]
fn what_is_typed_outlives_a_call() {
    let mut test = Test::new(some_texts());
    test.tap("Texts with Dad");
    test.tap("Message");
    test.type_text("On my");
    test.show(mum(ShownState::RingingHere));
    test.sees(&["Answer"]);
    test.show(some_texts());
    let field = test.node("Message", Role::TextField);
    assert_eq!(field.value.as_deref(), Some("On my"));
}

#[test]
fn texts_that_failed_are_told_apart() {
    let mut test = Test::new(texts([
        message(1, "one", MessageState::Failed),
        message(2, "two", MessageState::Unknown),
    ]));
    test.tap("Texts with Dad");
    test.sees(&["Failed", "Perhaps sent"]);
    let message = MessageId(1);
    assert_eq!(test.tap("Send again one"), [Ask::SendAgain { message }]);
}

#[test]
fn a_sender_without_a_number_cannot_be_answered() {
    let mut shown = some_texts();
    shown.threads[0].with = Sender::Name("Bank".into());
    shown.threads[0].name = None;
    shown.threads[0].has_more = true;
    let mut test = Test::new(shown);
    test.tap("Texts with Bank");
    test.sees(&["This sender can't be answered", "Older texts aren't shown"]);
    assert!(!test.has("Message") && !test.has("Call"));
}

#[test]
fn texts_are_read_only_when_they_are_seen() {
    let mut test = Test::new(quiet());
    test.tap("Text Dad");
    let with = Sender::Number(number(DAD));
    let ringing = Snapshot {
        calls: mum(ShownState::RingingHere).calls,
        ..some_texts()
    };
    assert_eq!(test.show(ringing), [], "the call lies on top of it");
    test.sees(&["1 unread text"]);
    assert_eq!(test.show(some_texts()), [Ask::MarkRead { with }]);
}

#[test]
fn devices_that_are_not_there() {
    let absent = |presence| Snapshot {
        clock: None,
        battery: None,
        network: None,
        devices: Devices::all(presence),
        ..some_texts()
    };
    for (presence, how) in [
        (Presence::Asking, "starting"),
        (Presence::Missing, "missing"),
        (Presence::Gone, "gone"),
        (Presence::Here, "unknown"),
    ] {
        let mut test = Test::new(absent(presence));
        for device in ["Clock", "Battery", "Network", "Calls", "Texts"] {
            let words = format!("{device} {how}");
            let only_values = ["Calls unknown", "Texts unknown"].contains(&words.as_str());
            assert_ne!(test.has(&words), only_values, "{words}");
        }
        let here = presence == Presence::Here;
        assert_eq!(test.enabled("Call Mum"), here);
        test.tap("Texts with Dad");
        assert_eq!(test.enabled("Send again"), here);
        test.tap("Message");
        test.type_text("x");
        assert_eq!(test.enabled("Send"), here);
    }
}

#[test]
fn the_status_in_words() {
    let mut shown = quiet();
    shown.network = Some(Network::None);
    shown.battery = Some(Battery {
        level: Percent::new(3).unwrap(),
        charging: true,
    });
    Test::new(shown).sees(&["No network", "3 %", "Charging"]);
}

#[test]
fn problems_are_shown_one_by_one() {
    let problem = |id, why| Problem {
        id: ProblemId(id),
        action: phone_api::Action::Dial,
        why,
    };
    let shown = |problems| Snapshot {
        problems,
        ..quiet()
    };
    let (first, second) = (problem(1, Why::NoAnswer), problem(2, Why::Gone));
    let mut test = Test::new(shown(vec![first.clone(), second]));
    test.sees(&["Calling didn't work: the device went away"]);
    let dismiss = |n| Ask::DismissProblem {
        problem: ProblemId(n),
    };
    assert_eq!(test.tap("Dismiss"), [dismiss(2)]);
    test.show(shown(vec![first]));
    test.sees(&["Calling didn't work: the device didn't answer"]);
    assert_eq!(test.tap("Dismiss"), [dismiss(1)]);
}

fn tap_at(x: i32, y: i32) -> ScreenCommand {
    ScreenCommand::Tap(Target::At { x, y })
}

fn tap_on(label: &str) -> ScreenCommand {
    ScreenCommand::Tap(Target::Label(label.into()))
}

fn type_it() -> ScreenCommand {
    let text = "x".into();
    ScreenCommand::Type { text }
}

/// The phone is another version, for example. Then the same can be asked again, and isn't taken for a double tap.
#[test]
fn what_the_phone_cannot_read_is_said_and_can_be_asked_again() {
    let mut test = Test::new(quiet());
    let dial = Ask::Dial {
        number: number(MUM),
    };
    let calling = "Calling didn't work: the phone and the screen don't understand each other";
    for _ in 0..2 {
        assert_eq!(test.tap("Call Mum"), [dial.clone()]);
        let request = dial.clone();
        assert_eq!(test.0.step(Event::Unanswered { request }), []);
        test.sees(&[calling]);
    }
}

#[test]
fn off_is_black_and_only_the_power_button_helps() {
    let mut test = Test::new(quiet());
    test.tap("Dialer");
    assert_eq!(test.press(sim_api::Key::Power), [Ask::TurnOff]);
    test.answer(Ask::TurnOff, Ok(()));
    let off = Snapshot {
        power: Power::Off,
        ..two_calls()
    };
    test.show(off);
    let tree = test.0.frame().tree(true);
    assert!(!tree.on && tree.root.children.is_empty());
    assert!(test.0.picture().rgb().all(|pixel| pixel == 0));
    for key in sim_api::Key::ALL {
        let asked = test.press(key);
        assert_eq!(asked.is_empty(), key != sim_api::Key::Power);
    }
    for command in [tap_at(270, 600), tap_on("Answer"), type_it()] {
        assert_eq!(test.command(command), Err(ScreenProblem::Off));
    }
    // By hand neither, and who watches isn't told of something that can't be done again.
    test.0.input(Input::Down { x: 270, y: 600 });
    let up = test.0.input(Input::Up { x: 270, y: 600 });
    assert_eq!((up.report, up.requests), (None, vec![]));
    // The battery may be empty. Nobody sees why, and nobody is told when it is on again.
    test.answer(Ask::TurnOn, Err(Refused::Off));
    assert_eq!(test.press(sim_api::Key::Power), [Ask::TurnOn]);
    test.show(quiet());
    test.sees(&["Contacts"]);
    assert!(!test.has("Dismiss"));
}

#[test]
fn without_a_connection() {
    let mut test = Test::new(some_texts());
    test.tap("Texts with Dad");
    test.tap("Message");
    test.type_text("On my way");
    test.tap("Send");
    assert_eq!(test.0.step(Event::Lost), []);
    test.sees(&["No connection"]);
    let power = ScreenCommand::Press(sim_api::Key::Power);
    for command in [tap_at(270, 600), tap_on("Dismiss"), type_it(), power] {
        assert_eq!(test.command(command), Err(ScreenProblem::NoConnection));
    }
    test.show(some_texts());
    // It may have been sent or not. The phone knows, and the user can look.
    test.sees(&["The phone went away. Look whether your text was sent"]);
    let field = test.node("Message", Role::TextField);
    assert_eq!(field.value.as_deref(), Some("On my way"));
}

#[test]
fn colours_and_sizes() {
    for theme in [Theme::LIGHT, Theme::DARK] {
        for screen in [Screen::A30, Screen::MODERN] {
            let test = Test::on(screen.theme(theme), two_calls());
            let tree = test.0.frame().tree(true);
            for what in [
                "button \"Answer\" color = theme.accept",
                "button \"Refuse\" color = theme.danger",
                "button \"Hang up\" color = theme.danger",
                "button \"Hold\" color = theme.disabled",
                "button \"Answer\" height >= 48",
                "heading \"Mum\" font_size >= 24",
            ] {
                let command = Command::from_line(&format!("expect {what}")).unwrap();
                let Some(Command::Screen(_, Act::Expect(what))) = command else {
                    panic!("{what}");
                };
                what.judge(&tree).unwrap_or_else(|why| panic!("{why}"));
            }
        }
    }
}

/// The app alone: it is a value, and needs no screen.
#[test]
fn the_app_starts_without_anything() {
    let mut app = test_screen::TestScreen::default();
    assert!(app.is_on());
    assert_eq!(app.power(), Some(vec![]));
    assert_eq!(app.step(Event::Connected), []);
}

/// 500 contacts are nothing special, and everybody waits while the rules are checked. Once it took 20 seconds. Far more than it
/// should take is allowed, as other tests run at the same time.
#[test]
fn rules_of_a_long_list_are_checked_quickly() {
    let contacts = (0..500).map(|n| Contact {
        name: format!("Somebody {n}"),
        number: number(&format!("+999{n:08}")),
    });
    let mut test = Test::new(Snapshot {
        contacts: contacts.collect(),
        ..quiet()
    });
    let start = std::time::Instant::now();
    assert_eq!(test.0.frame().violations(), []);
    let took = start.elapsed();
    println!("rules: {took:?}");
    assert!(took.as_secs() < 2, "{took:?}");

    // With its style it doesn't fit into a line. Then it says so, and what to ask for.
    let why = test.command(ScreenCommand::Tree { style: true });
    let style = true;
    assert_eq!(why, Err(ScreenProblem::TreeTooLong { style }));
    let why = why.unwrap_err().to_string();
    assert!(
        why.contains("1 MiB") && why.contains("without style"),
        "{why}"
    );
    let (done, _) = test.command(ScreenCommand::Tree { style: false }).unwrap();
    assert!(wire::encode(&done).is_ok());
}
