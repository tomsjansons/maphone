//! How the messages look, and the small functions on them.
use device_api::*;
use sim_api::*;

fn node(id: u32, label: &str, children: Vec<Node>) -> Node {
    Node {
        id: NodeId(id),
        role: if children.is_empty() {
            Role::Button
        } else {
            Role::Group
        },
        label: label.into(),
        value: None,
        enabled: true,
        focused: false,
        rect: Rect {
            x: 10,
            y: 20,
            width: 100,
            height: 50,
        },
        style: None,
        children,
    }
}

#[test]
fn commands_look_as_documented() {
    let mum = WorldCommand::CallFrom {
        who: Who::from_word("mum"),
    };
    assert_eq!(
        serde_json::to_string(&mum).unwrap(),
        r#"{"call_from":{"who":{"name":"mum"}}}"#
    );
    assert_eq!(
        Who::from_word("112"),
        Who::Number(PhoneNumber::new("112").unwrap())
    );
    assert_eq!(Who::from_word("hidden"), Who::Hidden);
    let tap = ScreenCommand::Tap(Target::Label("Answer".into()));
    assert_eq!(
        serde_json::to_string(&tap).unwrap(),
        r#"{"tap":{"label":"Answer"}}"#
    );
}

#[test]
fn colours() {
    let see_through = Color {
        r: 1,
        g: 2,
        b: 255,
        a: 128,
    };
    for (text, color) in [
        ("#0102ff", Color::rgb(1, 2, 255)),
        ("#0102ff80", see_through),
    ] {
        assert_eq!(color.to_string(), text);
        assert_eq!(Color::from_hex(text), Some(color));
    }
    for bad in ["", "#", "0102ff", "#0102f", "#+102ff", "#0102fg", "#š02ff"] {
        assert_eq!(Color::from_hex(bad), None, "{bad}");
    }
}

#[test]
fn rectangles() {
    let rect = Rect {
        x: -10,
        y: 0,
        width: 20,
        height: 1,
    };
    assert!(rect.contains(-10, 0) && rect.contains(9, 0));
    assert!(!rect.contains(10, 0) && !rect.contains(0, 1) && !rect.contains(-11, 0));
    assert_eq!(rect.middle(), (0, 0));
    let huge = Rect {
        x: i32::MAX,
        y: i32::MIN,
        width: u32::MAX,
        height: u32::MAX,
    };
    assert!(!huge.contains(0, i32::MAX) && huge.contains(i32::MAX, 0));
    huge.middle();
}

#[test]
fn a_tree_can_be_read_and_searched() {
    let root = node(
        0,
        "",
        vec![
            node(1, "Answer", vec![]),
            node(2, "", vec![node(3, "Refuse", vec![])]),
        ],
    );
    let tree = Tree {
        width: 540,
        height: 1132,
        scale: 150,
        on: true,
        theme: Default::default(),
        root,
    };
    let text = tree.to_string();
    assert!(text.starts_with("screen 540x1132, 150 %\n"), "{text}");
    let json = serde_json::to_string(&tree).unwrap();
    assert!(json.contains(r#""scale":150"#), "{json}");
    assert!(
        text.contains("\n  Button \"Answer\" at 10,20 100x50\n"),
        "{text}"
    );
    assert!(
        text.ends_with("\n    Button \"Refuse\" at 10,20 100x50"),
        "{text}"
    );
    assert_eq!(tree.labelled("Refuse")[0].id, NodeId(3));
    let ids: Vec<u32> = tree.nodes().iter().map(|(_, node)| node.id.0).collect();
    assert_eq!(ids, [0, 1, 2, 3]);
}

#[test]
fn the_deepest_tree_fits_through_the_wire() {
    let root = (0..49).fold(node(99, "x", vec![]), |inner, id| node(id, "", vec![inner]));
    let tree = Tree {
        width: 1,
        height: 1,
        scale: 100,
        on: true,
        theme: Default::default(),
        root,
    };
    assert_eq!(tree.nodes().last().unwrap().0 + 1, Tree::MAX_DEPTH);
    let line = wire::LineOf::<ScreenProtocol>::Answer {
        id: 1,
        body: Ok(ScreenDone::Tree(tree)),
    };
    let bytes = wire::encode(&line).unwrap();
    assert_eq!(
        wire::decode::<wire::LineOf<ScreenProtocol>>(&bytes).unwrap(),
        line
    );
}

#[test]
fn replies_say_what_happened() {
    let clock = WallTime::new(1_798_875_001_000, 120).unwrap();
    let time = |at| {
        WorldDone::Time {
            at: Millis(at),
            target: Millis(5000),
            clock,
        }
        .to_string()
    };
    assert_eq!(time(5000), "time: 2027-01-02 09:30:01");
    assert_eq!(time(1000), "time: 2027-01-02 09:30:01, 4000 ms to go");
    let problem = WorldProblem::NobodyCalled {
        name: "bob".into(),
        people: vec!["Anna".into(), "Mum".into()],
    };
    assert_eq!(
        problem.to_string(),
        "there is nobody called bob, only Anna, Mum"
    );
}

#[test]
fn what_a_screen_reports_does_the_same_again() {
    let label = Target::Label("Answer".into());
    let reports = [
        (
            ScreenReport::Tapped(label.clone()),
            r#"{"tapped":{"label":"Answer"}}"#,
            ScreenCommand::Tap(label),
        ),
        (
            ScreenReport::Tapped(Target::At { x: 3, y: 4 }),
            r#"{"tapped":{"at":{"x":3,"y":4}}}"#,
            ScreenCommand::Tap(Target::At { x: 3, y: 4 }),
        ),
        (
            ScreenReport::Typed {
                text: "čau".into()
            },
            r#"{"typed":{"text":"čau"}}"#,
            ScreenCommand::Type {
                text: "čau".into()
            },
        ),
    ];
    for (report, json, command) in reports {
        assert_eq!(serde_json::to_string(&report).unwrap(), json);
        assert_eq!(serde_json::from_str::<ScreenReport>(json).unwrap(), report);
        assert_eq!(ScreenCommand::from(report), command);
    }
}

#[test]
fn what_the_world_reports_can_be_read_back() {
    let command = WorldCommand::CallFrom {
        who: Who::from_word("mum"),
    };
    let report = WorldReport::Did {
        at: Millis(5),
        command,
        done: WorldDone::Calling {
            call: CallId(1),
            from: "Mum".into(),
        },
    };
    let json = r#"{"did":{"at":5,"command":{"call_from":{"who":{"name":"mum"}}},"done":{"calling":{"call":1,"from":"Mum"}}}}"#;
    assert_eq!(serde_json::to_string(&report).unwrap(), json);
    assert_eq!(serde_json::from_str::<WorldReport>(json).unwrap(), report);
}

#[test]
fn broken_rules_say_who_and_why() {
    let broken = BrokenRule {
        rule: "finger".into(),
        who: "Answer".into(),
        what: "is too small for a finger: 30x30, needs 72x72".into(),
    };
    let done = ScreenDone::Rules(vec![broken.clone(), broken]);
    let json = serde_json::to_string(&done).unwrap();
    assert!(
        json.starts_with(r#"{"rules":[{"rule":"finger","who":"Answer","what":"is "#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<ScreenDone>(&json).unwrap(), done);
    let line = "finger: \"Answer\" is too small for a finger: 30x30, needs 72x72";
    assert_eq!(done.to_string(), format!("{line}\n{line}"));
    assert_eq!(ScreenDone::Rules(vec![]).to_string(), "no rule is broken");
    assert_eq!(
        serde_json::to_string(&ScreenCommand::Rules).unwrap(),
        r#""rules""#
    );
}

#[test]
fn keys_and_roles() {
    for key in Key::ALL {
        let command = ScreenCommand::from(ScreenReport::Pressed(key));
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(
            serde_json::from_str::<ScreenCommand>(&json).unwrap(),
            command
        );
    }
    let power = serde_json::to_string(&ScreenCommand::Press(Key::Power)).unwrap();
    assert_eq!(power, r#"{"press":"power"}"#);
    let pressed = |key, on: Option<&str>| {
        let on = on.map(Into::into);
        ScreenDone::Pressed { key, on }.to_string()
    };
    assert_eq!(pressed(Key::Power, None), "pressed power");
    assert_eq!(
        pressed(Key::Enter, Some("Send")),
        "pressed enter on \"Send\""
    );
    assert_eq!(
        pressed(Key::Tab, None),
        "pressed tab, and nothing has the focus"
    );

    let target = Target::WithRole {
        role: Role::Button,
        label: "Answer".into(),
    };
    let json = serde_json::to_string(&ScreenCommand::Tap(target)).unwrap();
    assert_eq!(
        json,
        r#"{"tap":{"with_role":{"role":"button","label":"Answer"}}}"#
    );
}

#[test]
fn a_theme_has_names() {
    let root = node(0, "Answer", vec![]);
    let theme = [("accept".to_string(), Color::rgb(0x1a, 0x7f, 0x37))].into();
    let tree = Tree {
        width: 1,
        height: 1,
        scale: 100,
        on: true,
        theme,
        root,
    };
    let json = serde_json::to_string(&tree).unwrap();
    assert!(json.contains(r##""theme":{"accept":"#1a7f37"}"##), "{json}");
    assert_eq!(serde_json::from_str::<Tree>(&json).unwrap(), tree);
}

#[test]
fn why_nothing_can_be_done() {
    for (why, json, words) in [
        (ScreenProblem::Off, r#""off""#, "the screen is off"),
        (
            ScreenProblem::NoConnection,
            r#""no_connection""#,
            "the screen has no connection",
        ),
    ] {
        assert_eq!(serde_json::to_string(&why).unwrap(), json);
        assert_eq!(why.to_string(), words);
    }
}
