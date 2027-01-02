//! Layout, finding, tapping, typing and the rules.
mod common;
use common::*;
use sim_api::{Node, Role, ScreenProblem, Target};
use ui::*;

fn label(label: &str) -> Target {
    Target::Label(label.into())
}

fn node(frame: &Frame<Action>, label: &str) -> Node {
    let id = frame.find(label, None).unwrap();
    let tree = frame.tree(true);
    let node = tree.nodes().into_iter().find(|(_, node)| node.id == id);
    node.unwrap().1.clone()
}

fn place(frame: &Frame<Action>, label: &str) -> [i32; 4] {
    let rect = node(frame, label).rect;
    [rect.x, rect.y, rect.width as i32, rect.height as i32]
}

/// One pixel for each length, so numbers are easy to follow.
const PLAIN: Screen = Screen {
    width: 300,
    height: 400,
    scale: 100,
    ..Screen::A30
};

fn one(label: &str) -> Element<Action> {
    button(label, Action::Open(label.len()))
}

#[test]
fn both_screens_keep_all_rules() {
    let mut ui = Ui::new();
    for screen in [Screen::A30, Screen::MODERN] {
        for theme in [Theme::LIGHT, Theme::DARK] {
            for root in [
                call(),
                texts(""),
                texts("Jau braucu. Maize ir, pienu nopirkšu pa ceļam."),
            ] {
                let frame = ui.show(&screen.theme(theme), root);
                assert_eq!(frame.violations(), []);
            }
        }
    }
}

#[test]
fn room_is_shared() {
    let root = row(vec![
        one("f").width(Size::Fixed(50)),
        one("one").width(Size::Fill(1)),
        one("two").width(Size::Fill(2)),
    ])
    .gap(10)
    .padding(5, 10);
    let frame = Ui::new().show(&PLAIN, column(vec![root]));
    // 300 without the padding, the gaps and the first one leaves 210.
    assert_eq!(place(&frame, "f"), [10, 5, 50, 48]);
    assert_eq!(place(&frame, "one"), [70, 5, 70, 48]);
    assert_eq!(place(&frame, "two"), [150, 5, 140, 48]);
}

#[test]
fn children_are_aligned() {
    let mut ui = Ui::new();
    let mut at = |align| {
        let small = one("x").width(Size::Fixed(100)).height(Size::Fixed(60));
        let frame = ui.show(&PLAIN, stack(vec![small]).align(align));
        place(&frame, "x")
    };
    assert_eq!(at(Align::Start), [0, 0, 100, 60]);
    assert_eq!(at(Align::Center), [100, 170, 100, 60]);
    assert_eq!(at(Align::End), [200, 340, 100, 60]);
}

#[test]
fn lengths_follow_the_scale() {
    let mut ui = Ui::new();
    let tall = one("x").height(Size::Fixed(60));
    let (a30, modern) = (
        ui.show(&Screen::A30, column(vec![tall.clone()])),
        ui.show(&Screen::MODERN, column(vec![tall])),
    );
    assert_eq!(place(&a30, "x"), [0, 0, 540, 90]);
    assert_eq!(place(&modern, "x"), [0, 0, 1080, 180]);
}

#[test]
fn a_finger_taps_what_it_was_put_on() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, call());
    let (x, y) = node(&frame, "Answer").rect.middle();
    assert_eq!(ui.input(&mut frame, Input::Down { x, y }), None);
    assert!(
        node(&frame, "Answer").style.unwrap().opacity < 255,
        "one can see it"
    );
    assert_eq!(
        ui.input(&mut frame, Input::Up { x, y }),
        Some(Action::Answer)
    );
    // Away from it, and lifted there.
    ui.input(&mut frame, Input::Down { x, y });
    assert_eq!(ui.input(&mut frame, Input::Up { x: 5, y: 5 }), None);
    ui.input(&mut frame, Input::Down { x, y });
    ui.input(&mut frame, Input::Cancel);
    assert_eq!(ui.input(&mut frame, Input::Up { x, y }), None);
}

/// The other button must not be tapped only because it took the place while the finger was down.
#[test]
fn a_button_that_moves_under_the_finger_is_not_tapped() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&PLAIN, column(vec![one("Answer"), one("Refuse")]));
    let (x, y) = node(&frame, "Answer").rect.middle();
    ui.input(&mut frame, Input::Down { x, y });
    let mut frame = ui.show(&PLAIN, column(vec![one("Refuse"), one("Answer")]));
    assert_eq!(ui.input(&mut frame, Input::Up { x, y }), None);
}

#[test]
fn tapping_by_label() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, call());
    let (x, y) = node(&frame, "Answer").rect.middle();
    let tapped = Tapped {
        label: Some("Answer".into()),
        x,
        y,
        action: Some(Action::Answer),
    };
    assert_eq!(ui.tap(&mut frame, &label("Answer")), Ok(tapped.clone()));
    assert_eq!(ui.tap(&mut frame, &Target::At { x, y }), Ok(tapped));
    // Text that is no button, by position.
    let (x, y) = node(&frame, "Jānis Bērziņš").rect.middle();
    let nothing = ui.tap(&mut frame, &Target::At { x, y }).unwrap();
    assert_eq!((nothing.label, nothing.action), (None, None));
}

#[test]
fn why_a_tap_does_not_work() {
    let mut ui = Ui::new();
    let mut tap = |root, target: Target| {
        let mut frame = ui.show(&PLAIN, root);
        ui.tap(&mut frame, &target).unwrap_err()
    };
    let twice = || column(vec![one("x"), one("x"), one("y").enabled(false), one("z")]);
    assert_eq!(
        tap(twice(), label("Answer")),
        ScreenProblem::NoLabel {
            label: "Answer".into(),
            there_are: vec!["x".into(), "z".into()],
        }
    );
    let several = tap(twice(), label("x")).to_string();
    assert_eq!(
        several,
        "2 elements are called \"x\", tap one by its position: 150,24 150,72"
    );
    assert_eq!(
        tap(twice(), label("y")),
        ScreenProblem::Disabled { label: "y".into() }
    );
    let dialog = column(vec![text("Sure?")])
        .fill(Tone::Scrim)
        .label("dialog");
    assert_eq!(
        tap(stack(vec![twice(), dialog]), label("z")),
        ScreenProblem::Covered {
            label: "z".into(),
            by: "dialog".into(),
        }
    );
    let outside = ScreenProblem::Outside {
        width: 300,
        height: 400,
    };
    assert_eq!(tap(twice(), Target::At { x: 300, y: 0 }), outside);
    // It has no room at all, as the one above takes everything.
    let full = column(vec![text("").height(Size::Fixed(400)), one("z")]);
    assert_eq!(tap(full, label("z")), outside);
}

#[test]
fn a_label_twice_means_the_button() {
    let mut ui = Ui::new();
    let inside = column(vec![text("Mum"), text("Tonight?")]);
    let root = column(vec![
        heading("Mum"),
        button_with("Mum", inside, Action::Open(1)),
    ]);
    let mut frame = ui.show(&PLAIN, root);
    for words in ["Mum", "Tonight?"] {
        let tapped = ui.tap(&mut frame, &label(words)).unwrap();
        assert_eq!(tapped.label.as_deref(), Some("Mum"));
        assert_eq!(tapped.action, Some(Action::Open(1)));
    }
}

#[test]
fn tapping_by_label_and_role() {
    let mut ui = Ui::new();
    let root = || {
        column(vec![
            heading("Mum"),
            one("Mum").key("first"),
            one("Mum").role(Role::Switch).key("second"),
        ])
    };
    let mut frame = ui.show(&PLAIN, root());
    assert!(ui.tap(&mut frame, &label("Mum")).is_err());
    let mut tap = |role| {
        let label = "Mum".into();
        let tapped = ui.tap(&mut frame, &Target::WithRole { role, label });
        tapped.map(|tapped| tapped.y)
    };
    let (button, switch) = (tap(Role::Button).unwrap(), tap(Role::Switch).unwrap());
    assert!(button < switch);
    assert_eq!(
        tap(Role::Heading),
        Err(ScreenProblem::NotTappable {
            label: "Mum".into()
        })
    );
    assert!(matches!(tap(Role::List), Err(ScreenProblem::NoRole { .. })));
}

#[test]
fn what_a_finger_would_tap() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, texts(""));
    let (x, y) = node(&frame, "Text 3").rect.middle();
    assert_eq!(ui.would_tap(&frame, x, y), None);
    ui.input(&mut frame, Input::Down { x, y });
    let id = frame.find_to_tap("Text 3").unwrap();
    assert_eq!(ui.would_tap(&frame, x, y), Some(Some(id)));
    ui.input(&mut frame, Input::Move { x, y: y - 100 });
    assert_eq!(ui.would_tap(&frame, x, y - 100), None);
    ui.input(&mut frame, Input::Up { x, y: y - 100 });
    ui.input(&mut frame, Input::Down { x: 1, y: 1 });
    assert_eq!(ui.would_tap(&frame, 1, 1), Some(None));
}

#[test]
fn tapping_scrolls_there_first() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, texts(""));
    assert_eq!(node(&frame, "Text 30").style.unwrap().visible, None);
    for number in [30, 1, 15] {
        let tapped = ui
            .tap(&mut frame, &label(&format!("Text {number}")))
            .unwrap();
        assert_eq!(tapped.action, Some(Action::Open(number)));
    }
    // It stays there when the tree is built anew, and elsewhere starts from the top.
    let before = place(&frame, "Text 15");
    let mut frame = ui.show(&Screen::A30, texts("new"));
    assert_eq!(place(&frame, "Text 15"), before);
    // A finger that moves scrolls, and taps nothing.
    let (x, y) = node(&frame, "Text 15").rect.middle();
    ui.input(&mut frame, Input::Down { x, y });
    ui.input(&mut frame, Input::Move { x, y: y + 200 });
    assert_eq!(ui.input(&mut frame, Input::Up { x, y: y + 200 }), None);
    assert_eq!(place(&frame, "Text 15")[1], before[1] + 200);
    ui.show(&Screen::A30, call());
    let frame = ui.show(&Screen::A30, texts(""));
    assert!(node(&frame, "Text 1").style.unwrap().visible.is_some());
}

#[test]
fn typing() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, texts("Jā"));
    assert_eq!(ui.type_text(&frame, "x"), Err(ScreenProblem::NoField));
    ui.tap(&mut frame, &label("Message")).unwrap();
    assert!(node(&frame, "Message").focused);
    // The focus stays when the tree is built anew.
    let mut frame = ui.show(&Screen::A30, texts("Jā"));
    let typed = ui.type_text(&frame, ", ē\n!").unwrap();
    assert_eq!(
        (typed.into.as_str(), typed.value.as_str()),
        ("Message", "Jā, ē!")
    );
    let mut key = |key| ui.input(&mut frame, Input::Key(key));
    assert_eq!(key(Key::Backspace), Some(Action::Write("J".into())));
    assert_eq!(key(Key::Enter), Some(Action::Send));
    assert_eq!(key(Key::Tab), None);
    assert_eq!(
        key(Key::Enter),
        Some(Action::Send),
        "the button behind the field"
    );
    key(Key::Escape);
    assert_eq!(key(Key::Enter), None);
}

#[test]
fn a_long_value_shows_its_end() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&Screen::A30, texts(&"long ".repeat(50)));
    ui.tap(&mut frame, &label("Message")).unwrap();
    let style = node(&frame, "Message").style.unwrap();
    assert!(style.text_cut_off);
    assert_eq!(frame.violations(), []);
}

#[test]
fn what_is_described() {
    let mut ui = Ui::new();
    let dialog = column(vec![text("Sure?")]).fill(Tone::Surface);
    let layers = stack(vec![
        column(vec![one("below")]),
        dialog,
        text("free").color(Tone::Muted),
    ]);
    let frame = ui.show(&PLAIN, layers);
    let below = node(&frame, "below");
    let dialog = node(&frame, "Sure?").id.0 - 1;
    let style = below.style.unwrap();
    assert!(style.covered_by.iter().any(|id| id.0 == dialog));
    assert_eq!(style.background.unwrap().theme.as_deref(), Some("button"));
    assert_eq!(style.color.unwrap().theme.as_deref(), Some("on_button"));
    assert_eq!(style.behind, Some(Theme::LIGHT.color(Tone::Button)));
    let free = node(&frame, "free").style.unwrap();
    assert_eq!(free.behind, Some(Theme::LIGHT.color(Tone::Surface)));
    assert_eq!(free.font.as_deref(), Some("Inter"));
    assert!(node(&frame, "Sure?").role == Role::Label && below.role == Role::Button);
    assert!(
        frame
            .tree(false)
            .nodes()
            .iter()
            .all(|(_, node)| node.style.is_none())
    );
}

#[test]
fn names_of_colours() {
    for tone in Tone::ALL {
        assert_eq!(Tone::from_name(tone.name()), Some(tone));
    }
    assert_eq!(Tone::from_name("blue"), None);
}

#[test]
fn colours_can_be_told_apart() {
    for theme in [Theme::LIGHT, Theme::DARK] {
        for below in Tone::ALL {
            // The focus is a line, a scrim is never below text, and there is no text on a screen that is off.
            let on: &[Tone] = match below {
                Tone::Background | Tone::Surface | Tone::Field => &[Tone::Text, Tone::Muted],
                Tone::Button | Tone::Accept | Tone::Danger | Tone::Disabled => &[below.on()],
                _ => continue,
            };
            for on in on {
                let contrast = theme.contrast(*on, below);
                assert!(contrast >= 450, "{on:?} on {below:?}: {contrast}");
            }
        }
        // What isn't text needs 3 to 1.
        for line in [Tone::Line, Tone::Focus] {
            assert!(theme.contrast(line, Tone::Background) >= 300, "{line:?}");
            assert!(theme.contrast(line, Tone::Field) >= 300, "{line:?}");
        }
    }
    let (black, white) = (Tone::Off, Tone::Surface);
    assert_eq!(Theme::LIGHT.contrast(black, white), 2100);
}

#[test]
fn broken_rules_are_found() {
    let mut ui = Ui::new();
    let mut rules = |root: Element<Action>| {
        let frame = ui.show(&PLAIN, root);
        let broken = frame.violations().into_iter();
        broken
            .map(|broken| (broken.rule, broken.who))
            .collect::<Vec<_>>()
    };
    let long = "a rather long text that needs several lines on a screen as narrow as this one";
    let x = |rule| vec![(rule, "x".to_string())];
    assert_eq!(rules(text("x").color(Tone::Background)), x(Rule::Contrast));
    assert_eq!(rules(text("x").opacity(60)), x(Rule::Contrast));
    assert_eq!(
        rules(column(vec![one("x").padding(0, 0).height(Size::Fixed(47))])),
        x(Rule::Finger)
    );
    let short = text(long).label("x").height(Size::Fixed(30));
    assert_eq!(rules(column(vec![short.clone()])), x(Rule::CutOff));
    assert_eq!(rules(column(vec![text(long).shorten(1)])), []);
    // Cut off by its place, and not by the number of lines that is wanted.
    assert_eq!(rules(column(vec![short.shorten(2)])), x(Rule::CutOff));
    let wide = spacer().width(Size::Fixed(301)).label("x");
    assert_eq!(rules(column(vec![wide])), x(Rule::Room));
    let deep = (0..60).fold(text("x"), |inner, _| column(vec![inner]));
    assert_eq!(rules(deep), [(Rule::Depth, "group".to_string())]);
}

#[test]
fn text_breaks_only_where_it_must() {
    let mut ui = Ui::new();
    let words = "Kad būsi mājās?";
    let root = row(vec![text(words), spacer()]);
    let frame = ui.show(&PLAIN, root.align(Align::Start));
    let [_, _, width, height] = place(&frame, words);
    assert!(width < 150 && height == 20, "{width}x{height}");
    let narrow = text(words).width(Size::Fixed(60));
    let frame = ui.show(&PLAIN, column(vec![narrow]));
    assert!(place(&frame, words)[3] >= 40);
}

/// `below`, and something on top of this height that no finger gets through.
fn under(below: Element<Action>, height: Size) -> Element<Action> {
    let top = column(vec![]).fill(Tone::Surface).label("top");
    stack(vec![below, column(vec![top.height(height)])])
}

#[test]
fn keys_do_not_reach_what_is_covered() {
    let mut ui = Ui::new();
    let form = || {
        column(vec![
            field("Message", "ab", Action::Write).submit(Action::Send),
            one("button"),
        ])
    };
    // The same elements around it both times, or it would be another one.
    let alone = || stack(vec![form()]);
    let covered = || under(form(), Size::Fill(1));
    for (name, keys) in [
        ("Message", &[Key::Enter, Key::Backspace][..]),
        ("button", &[Key::Enter]),
    ] {
        ui.forget();
        let mut frame = ui.show(&PLAIN, alone());
        while !node(&frame, name).focused {
            ui.input(&mut frame, Input::Key(Key::Tab));
        }
        let mut frame = ui.show(&PLAIN, covered());
        for key in keys {
            assert_eq!(ui.input(&mut frame, Input::Key(*key)), None, "{key:?}");
        }
        assert_eq!(ui.input(&mut frame, Input::Text("c".into())), None);
        if name == "Message" {
            let problem = ScreenProblem::Covered {
                label: name.into(),
                by: "top".into(),
            };
            assert_eq!(ui.type_text(&frame, "c"), Err(problem));
        }
        let covered = frame.tree(false);
        assert!(covered.nodes().iter().all(|(_, node)| !node.focused));
        // Neither this key nor a tap on what lies on top takes the focus away.
        ui.input(&mut frame, Input::Key(Key::Escape));
        ui.tap(&mut frame, &Target::At { x: 9, y: 9 }).unwrap();
        let mut frame = ui.show(&PLAIN, alone());
        assert!(node(&frame, name).focused, "it is back");
        assert!(ui.input(&mut frame, Input::Key(Key::Enter)).is_some());
    }
}

/// Also when it is scrolled away, in a list that is covered.
#[test]
fn keys_and_scrolling() {
    let mut ui = Ui::new();
    let form = || {
        let space = spacer().height(Size::Fixed(900));
        list(vec![field("Message", "", Action::Write), space])
    };
    let mut frame = ui.show(&PLAIN, form());
    ui.tap(&mut frame, &label("Message")).unwrap();
    let wheel = Input::Wheel {
        x: 9,
        y: 9,
        by: 500,
    };
    ui.input(&mut frame, wheel);
    assert_eq!(node(&frame, "Message").style.unwrap().visible, None);
    assert!(ui.type_text(&frame, "c").is_ok());
    // The element around both has to be the same, or the field would be another one.
    let layers = |top: bool| {
        let top = column(vec![]).fill(Tone::Surface).opacity(u8::from(top));
        stack(vec![form(), top])
    };
    let mut frame = ui.show(&PLAIN, layers(false));
    ui.tap(&mut frame, &label("Message")).unwrap();
    let wheel = Input::Wheel {
        x: 9,
        y: 9,
        by: 500,
    };
    ui.input(&mut frame, wheel);
    assert!(ui.type_text(&frame, "c").is_ok());
    let frame = ui.show(&PLAIN, layers(true));
    assert!(matches!(
        ui.type_text(&frame, "c"),
        Err(ScreenProblem::Covered { .. })
    ));
}

#[test]
fn huge_text_is_drawn() {
    let mut ui = Ui::new();
    let screen = Screen {
        scale: 1000,
        ..PLAIN
    };
    let frame = ui.show(&screen, text("Ķg").text_size(u16::MAX));
    let size = node(&frame, "Ķg").style.unwrap().font_size;
    assert_eq!(size, Some(2_000));
    ui.draw(&frame);
}

/// Whether a scenario that expects this would go on.
fn is_so(tree: &sim_api::Tree, what: &str) -> bool {
    use scenario::{Act, Command};
    match Command::from_line(&format!("expect {what}")) {
        Ok(Some(Command::Screen(_, Act::Expect(what)))) => what.judge(tree).is_ok(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn lengths_mean_the_same_on_every_screen() {
    let mut ui = Ui::new();
    for scale in [25, 100, 125, 150, 300, 333, 1000] {
        let screen = Screen { scale, ..PLAIN };
        let root = column(vec![
            one("x").height(Size::Fixed(21)).width(Size::Fixed(27)),
        ]);
        let frame = ui.show(&screen, root.align(Align::Start));
        let tree = frame.tree(true);
        assert_eq!(u32::from(tree.scale), scale);
        for (length, n) in [("height", 21), ("width", 27), ("font_size", 16)] {
            let is = |sign: &str, n: u32| is_so(&tree, &format!("\"x\" {length} {sign} {n}"));
            assert!(is("=", n) && is(">=", n) && is("<=", n), "{scale} %");
            assert!(!is(">=", n + 4) && !is("<=", n - 4), "{scale} %");
        }
    }
}

#[test]
fn contrast_counts_where_nothing_is_on_top() {
    let mut ui = Ui::new();
    let mut broken = |height| {
        let words = text("x").color(Tone::Background).height(Size::Fixed(60));
        let frame = ui.show(&PLAIN, under(words.text_size(40), height));
        let broken = frame.violations().into_iter();
        broken.map(|broken| broken.rule).collect::<Vec<_>>()
    };
    assert_eq!(broken(Size::Fixed(5)), [Rule::Contrast]);
    assert_eq!(broken(Size::Fixed(30)), [Rule::Contrast]);
    assert_eq!(broken(Size::Fill(1)), []);
}

#[test]
fn contrast_counts_in_what_is_scrolled_away() {
    let mut ui = Ui::new();
    let space = || spacer().height(Size::Fixed(900));
    let pale = |tone| text("x").color(tone);
    for (tone, count) in [(Tone::Surface, 1), (Tone::Text, 0)] {
        for inner in [
            pale(tone),
            list(vec![space(), pale(tone)]).height(Size::Fixed(100)),
        ] {
            let root = list(vec![space(), inner, space()]).fill(Tone::Surface);
            let frame = ui.show(&PLAIN, root);
            assert_eq!(node(&frame, "x").style.unwrap().visible, None);
            let broken = frame.violations();
            assert_eq!(broken.len(), count, "{broken:?}");
            assert!(broken.iter().all(|one| one.rule == Rule::Contrast));
        }
    }
}

#[test]
fn only_what_can_be_tapped_is_tapped_by_label() {
    let mut ui = Ui::new();
    // A tap on the text would go through it.
    let root = stack(vec![
        one("behind"),
        text("Mum").text_align(TextAlign::Center),
    ]);
    let mut frame = ui.show(&PLAIN, root);
    let problem = ui.tap(&mut frame, &label("Mum")).unwrap_err();
    assert_eq!(
        problem,
        ScreenProblem::NotTappable {
            label: "Mum".into()
        }
    );
    assert_eq!(
        problem.to_string(),
        "\"Mum\" is there, but isn't something that can be tapped. A tap by position is possible"
    );
    let (x, y) = node(&frame, "Mum").rect.middle();
    let tapped = ui.tap(&mut frame, &Target::At { x, y }).unwrap();
    assert_eq!(tapped.label.as_deref(), Some("behind"));
}

#[test]
fn finding_one_of_several() {
    let mut ui = Ui::new();
    let root = column(vec![
        heading("Mum"),
        button_with("Mum", text("Mum"), Action::Open(1)),
        button_with("Dad", text("Hello"), Action::Open(2)),
    ]);
    let mut frame = ui.show(&PLAIN, root.clone());
    let role = |frame: &Frame<Action>, label: &str, role| {
        let id = frame.find(label, role)?;
        let tree = frame.tree(false);
        let nodes = tree.nodes();
        let found = nodes.iter().find(|(_, node)| node.id == id);
        Ok::<_, ScreenProblem>(found.unwrap().1.role)
    };
    let several = frame.find("Mum", None).unwrap_err();
    assert!(matches!(several, ScreenProblem::Several { at, .. } if at.len() == 2));
    for one in [Role::Heading, Role::Button, Role::Label] {
        assert_eq!(role(&frame, "Mum", Some(one)), Ok(one));
    }
    assert_eq!(role(&frame, "Hello", None), Ok(Role::Button));
    assert_eq!(role(&frame, "Hello", Some(Role::Button)), Ok(Role::Button));
    assert_eq!(role(&frame, "Hello", Some(Role::Label)), Ok(Role::Label));
    assert_eq!(
        frame
            .find("Hello", Some(Role::Switch))
            .unwrap_err()
            .to_string(),
        "\"Hello\" has the role [Label], not Switch"
    );
    let button = frame.find("Mum", Some(Role::Button));
    assert_eq!(frame.find_to_tap("Mum"), button);
    assert!(ui.tap(&mut frame, &label("Mum")).is_ok());

    // What is covered doesn't count, if there is another one.
    let dialog = column(vec![
        text("Mum"),
        one("Mum").width(Size::Fixed(100)),
        one("Dad"),
    ]);
    let covered = stack(vec![root.clone(), dialog.fill(Tone::Surface)]);
    let mut frame = ui.show(&PLAIN, covered);
    let found = frame.find("Mum", Some(Role::Button)).unwrap();
    assert!(found > frame.find("Hello", None).unwrap(), "the later one");
    let tapped = ui.tap(&mut frame, &label("Mum")).unwrap();
    assert_eq!(tapped.action, Some(Action::Open(3)));
    // But text is never meant by a tap, even if the button is covered.
    let note = column(vec![text("Mum")]).fill(Tone::Surface);
    let mut frame = ui.show(&PLAIN, stack(vec![root, note]));
    assert_eq!(role(&frame, "Mum", None), Ok(Role::Label));
    assert!(matches!(
        ui.tap(&mut frame, &label("Mum")),
        Err(ScreenProblem::Covered { .. })
    ));
}

/// Twenty buttons in a list, and bars of this height on top at both ends.
fn floating(height: u16) -> Element<Action> {
    let bar = || {
        let bar = column(vec![]).fill(Tone::Surface);
        bar.height(Size::Fixed(height)).label("bar")
    };
    let buttons = (1..=20).map(|n| button(format!("Nr. {n}"), Action::Open(n)));
    let space = || spacer().height(Size::Fixed(150));
    let inside = [space()].into_iter().chain(buttons).chain([space()]);
    stack(vec![
        list(inside.collect()),
        column(vec![bar(), spacer(), bar()]),
    ])
}

#[test]
fn scrolling_gets_it_out_from_under_something() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&PLAIN, floating(150));
    for n in [20, 1, 10, 9, 11, 2] {
        let name = format!("Nr. {n}");
        let tapped = ui.tap(&mut frame, &label(&name)).unwrap();
        assert_eq!(tapped.action, Some(Action::Open(n)));
        assert!((150..250).contains(&tapped.y), "{}", tapped.y);
    }
    // With keys too. Each of them is reached and shown.
    ui.forget();
    let mut frame = ui.show(&PLAIN, floating(150));
    for n in 1..=20 {
        ui.input(&mut frame, Input::Key(Key::Tab));
        let action = ui.input(&mut frame, Input::Key(Key::Enter));
        assert_eq!(action, Some(Action::Open(n)));
    }
}

#[test]
fn a_tap_finds_the_part_that_is_free() {
    let mut ui = Ui::new();
    let wide = |width| {
        let top = column(vec![]).fill(Tone::Surface).width(Size::Fixed(width));
        stack(vec![
            column(vec![one("x")]),
            row(vec![top]).align(Align::Stretch),
        ])
    };
    let mut frame = ui.show(&PLAIN, wide(200));
    let tapped = ui.tap(&mut frame, &label("x")).unwrap();
    assert_eq!((tapped.x, tapped.y), (250, 24));
    assert!(tapped.action.is_some());
    let mut frame = ui.show(&PLAIN, wide(300));
    assert!(ui.tap(&mut frame, &label("x")).is_err());
}

#[test]
fn a_tap_that_fails_scrolls_nothing() {
    let mut ui = Ui::new();
    let mut frame = ui.show(&PLAIN, floating(200));
    let wheel = Input::Wheel {
        x: 150,
        y: 200,
        by: 77,
    };
    ui.input(&mut frame, wheel);
    let before = frame.tree(true);
    let problem = ui.tap(&mut frame, &label("Nr. 20")).unwrap_err();
    assert_eq!(problem.to_string(), "\"Nr. 20\" is covered by \"bar\"");
    assert_eq!(frame.tree(true), before);
    assert_eq!(ui.show(&PLAIN, floating(200)).tree(true), before);
}

#[test]
fn a_button_that_vanishes_under_the_finger_leaves_the_focus() {
    let mut ui = Ui::new();
    let form = |buttons: Vec<Element<Action>>| {
        column(vec![field("Message", "", Action::Write), column(buttons)])
    };
    let mut frame = ui.show(&PLAIN, form(vec![one("x")]));
    ui.tap(&mut frame, &label("Message")).unwrap();
    let (x, y) = node(&frame, "x").rect.middle();
    ui.input(&mut frame, Input::Down { x, y });
    let mut frame = ui.show(&PLAIN, form(vec![]));
    assert_eq!(ui.input(&mut frame, Input::Up { x, y }), None);
    assert!(node(&frame, "Message").focused);
    // A tap next to everything still takes it away.
    ui.tap(&mut frame, &Target::At { x, y }).unwrap();
    assert!(!node(&frame, "Message").focused);
}

/// Otherwise nobody knows that there is more.
#[test]
fn a_list_that_scrolls_has_a_bar() {
    let mut ui = Ui::new();
    let mut bar = |count: usize, wheel: i32| {
        ui.forget();
        let entries = (0..count).map(|n| {
            text(format!("{n}"))
                .height(Size::Fixed(100))
                .fill(Tone::Surface)
        });
        let root: Element<Action> = column(vec![list(entries.collect())]);
        let mut frame = ui.show(&PLAIN, root);
        ui.input(
            &mut frame,
            Input::Wheel {
                x: 9,
                y: 9,
                by: wheel,
            },
        );
        let picture = ui.draw(&frame);
        let line = PLAIN.theme.color(Tone::Line);
        let high = (0..400).filter(|y| picture.pixel(299, *y) == Some(line));
        let high: Vec<u32> = high.collect();
        high.first().map(|first| (*first, high.len()))
    };
    assert_eq!(bar(4, 0), None, "all of it can be seen");
    assert_eq!(bar(8, 0), Some((0, 200)));
    assert_eq!(bar(8, 200), Some((100, 200)));
    assert_eq!(bar(8, 9999), Some((200, 200)));
    assert_eq!(bar(200, 0), Some((0, 24)));
}
