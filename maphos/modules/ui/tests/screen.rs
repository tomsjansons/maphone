//! Layout, finding, tapping, typing, comparing and the rules.
mod common;
use common::*;
use sim_api::{Node, Role, ScreenProblem, Target};
use ui::*;

fn label(label: &str) -> Target {
    Target::Label(label.into())
}

fn node(frame: &Frame<Action>, label: &str) -> Node {
    let id = frame.find(label).unwrap();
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
    // Text that is no button.
    let nothing = ui.tap(&mut frame, &label("Jānis Bērziņš")).unwrap();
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
fn comparing() {
    let mut ui = Ui::new();
    let frame = ui.show(&Screen::A30, call());
    let answer = node(&frame, "Answer");
    let color = |tone| compare(&answer, &Expect::Color(Part::Whole, tone));
    assert_eq!(color(Tone::Accept), Ok(()));
    assert_eq!(
        color(Tone::Danger).unwrap_err(),
        "\"Answer\" has the colour accept (#1a7f37), not danger"
    );
    assert_eq!(compare(&answer, &Expect::Enabled(true)), Ok(()));
    assert_eq!(
        compare(&answer, &Expect::Enabled(false)).unwrap_err(),
        "\"Answer\" is enabled"
    );
    let height = |comparison, n| compare(&answer, &Expect::Length(Length::Height, comparison, n));
    assert_eq!(height(Comparison::AtLeast, 72), Ok(()));
    assert_eq!(
        height(Comparison::AtLeast, 73).unwrap_err(),
        "\"Answer\" has the height 72, not at least 73"
    );
    let plain = frame.tree(false);
    let plain = plain.labelled("Answer")[0];
    assert!(compare(plain, &Expect::Color(Part::Text, Tone::Accept)).is_err());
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
