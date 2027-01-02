//! Scenarios, played on the real world with a small phone.
mod common;
use common::Outside;
use device_api::{Millis, WallTime};
use scenario::*;
use sim_api::*;

/// The one from the roadmap.
const MUM: &str = r#"
# mum calls, dad texts, the battery is dying
battery 3
call from mum
text from dad "Kad būsi mājās?"
expect "Mum"
expect "Answer"
tap "Answer"
time +10s
expect "00:10"
battery 0
expect off
"#;

#[test]
fn the_scenario_of_the_roadmap() {
    let mut outside = Outside::new();
    let told = outside.passes(MUM);
    assert_eq!(
        told,
        [
            "line 3: battery 3 -> battery: 3%",
            "line 4: call from mum -> call 1 from Mum: ringing here",
            "line 5: text from dad \"Kad būsi mājās?\" -> text from Dad: arrived",
            "line 6: expect \"Mum\" -> it is so",
            "line 7: expect \"Answer\" -> it is so",
            "line 8: tap \"Answer\" -> tapped \"Answer\" at 1,1",
            "line 9: time +10s -> time: 2027-01-04 09:00:10",
            "line 10: expect \"00:10\" -> it is so",
            "line 11: battery 0 -> battery: 0%",
            "line 12: expect off -> it is so",
        ]
    );
    // The phone was woken each second, and nothing was jumped over.
    let moves = outside.steps.iter().filter(|step| step.starts_with("Time"));
    assert_eq!(moves.count(), 10);
    assert_eq!(outside.world.at(), Millis::secs(10));
}

#[test]
fn time_stops_at_what_is_due() {
    let mut outside = Outside::new();
    // She waits 45 seconds.
    outside.passes("call from mum\ntime +1h\nexpect \"Call ended\"");
    let moves: Vec<_> = outside.steps[1..3].to_vec();
    assert_eq!(
        moves,
        [
            "TimeBy { by: Millis(3600000) }",
            "TimeTo { at: Millis(3600000) }"
        ]
    );
}

#[test]
fn waiting() {
    let mut outside = Outside::new();
    let told = outside.passes(
        "call from mum\nwait \"Answer\"\nwait \"Call ended\"\nwait not \"Answer\" within 0s",
    );
    assert_eq!(
        told[1..],
        [
            "line 2: wait \"Answer\" -> it is so already",
            "line 3: wait \"Call ended\" -> it is so after 45s",
            "line 4: wait not \"Answer\" within 0s -> it is so already",
        ]
    );
    // It stops where it was found, and doesn't go on to the limit.
    assert_eq!(outside.world.at(), Millis::secs(45));

    let mut outside = Outside::new();
    let why = outside.fails("call from mum\nwait \"Call ended\" within 30s");
    assert_eq!(
        why,
        "line 2: wait \"Call ended\" within 30s -> FAILED: expected \"Call ended\", but nothing is called that. \
         The closest: \"Answer\", \"Hang up\", \"Mum\". Waited 30s"
    );
    assert_eq!(outside.world.at(), Millis::secs(30));
}

#[test]
fn it_stops_at_the_first_failure() {
    let mut outside = Outside::new();
    let (told, result) = outside.play("battery 3\nother side answers\nbattery 9");
    assert_eq!(told.len(), 1);
    let failed = result.unwrap_err();
    assert_eq!(failed.why, Why::World(WorldProblem::NoCall));
    assert_eq!(
        failed.to_string(),
        "line 2: other side answers -> FAILED: there is no such call"
    );
    assert_eq!(outside.situation().battery.level.get(), 3);
}

#[test]
fn failures_say_what_is_there() {
    let mut outside = Outside::new();
    outside.passes("call from mum");
    for (line, why) in [
        (
            "expect \"Answre\"",
            "expected \"Answre\", but nothing is called that. The closest: \"Answer\", ",
        ),
        ("expect \"Ans\"", "The closest: \"Answer\", "),
        (
            "expect not \"Mum\"",
            "expected not \"Mum\", but it is there: label at 10,20 200x72",
        ),
        ("expect \"Answer\" disabled", "but it is enabled"),
        ("expect \"Answer\" focused", "but it isn't focused"),
        (
            "expect \"Answer\" color = theme.danger",
            "expected \"Answer\" color = theme.danger, but it has theme.accept, which is #1a7f37",
        ),
        (
            "expect \"Mum\" color = theme.text",
            "but it has #ffffff, which isn't from the theme",
        ),
        ("expect \"Mum\" background = theme.text", "but it has none"),
        ("expect \"Answer\" height >= 73", "but it has 72"),
        ("expect \"Mum\" value = \"x\"", "but it has none"),
        ("expect \"Mum\" font = \"x\"", "but it has \"Inter\""),
        ("expect off", "expected off, but the screen is on"),
        (
            "tap \"Mum\"",
            "\"Mum\" is there, but it isn't something to tap",
        ),
        (
            "tap \"Decline\"",
            "nothing is called \"Decline\", only \"Answer\"",
        ),
        ("type \"x\"", "no field is ready to be typed into"),
        (
            "call from bob",
            "there is nobody called bob, only Anna, Mum",
        ),
    ] {
        let said = outside.fails(line);
        assert!(said.contains(why), "{line}: {said}");
    }
    for line in [
        "expect \"Answer\" color = theme.accept",
        "expect \"Answer\" color = #1a7f37",
        "expect \"Answer\" color != theme.danger",
        "expect \"Answer\" text_color = #ffffff",
        "expect \"Answer\" height >= 72",
        "expect \"Answer\" height <= 72",
        "expect \"Answer\" height < 73",
        "expect \"Answer\" height != 73",
        "expect \"Answer\" x = 10",
        "expect \"Answer\" border_width = 0",
        "expect \"Answer\" font_size = 24",
        "expect \"Answer\" enabled",
        "expect not \"answer\"",
        "expect on",
        "expect rules",
        "tap 3,4",
    ] {
        outside.passes(line);
    }
    outside.passes("battery 0");
    assert!(
        outside
            .fails("expect \"Mum\"")
            .contains("but the screen is off")
    );
}

#[test]
fn rules() {
    let mut outside = Outside::new();
    let broken = BrokenRule {
        rule: "finger".into(),
        who: "Answer".into(),
        what: "is too small".into(),
    };
    outside.broken = vec![broken; 7];
    let said = outside.fails("expect rules");
    let one = "finger: \"Answer\" is too small; ";
    let all = one.repeat(5);
    assert!(
        said.ends_with(&format!("but 7 are broken: {all}...")),
        "{said}"
    );
}

fn screen(children: Vec<Node>) -> Tree {
    let mut root = common::node(0, Role::Window, "", None);
    root.children = children;
    Tree {
        width: 540,
        height: 1132,
        on: true,
        root,
    }
}

/// Judges one line.
fn judge(tree: &Tree, line: &str) -> Result<(), String> {
    match Command::from_line(line) {
        Ok(Some(Command::Screen(_, Act::Expect(what)))) => {
            what.judge(tree).map_err(|why| why.to_string())
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_is_typed_can_be_found() {
    let mut field = common::node(1, Role::TextField, "Message", None);
    field.value = Some("On my way".into());
    let mut switch = common::node(2, Role::Switch, "Wi-Fi", None);
    switch.value = Some("true".into());
    let tree = screen(vec![field, switch]);
    for line in [
        "expect \"On my way\"",
        "expect \"Message\" value = \"On my way\"",
        "expect \"Wi-Fi\" value = \"true\"",
        // Nobody reads that on the screen.
        "expect not \"true\"",
    ] {
        assert_eq!(judge(&tree, line), Ok(()), "{line}");
    }
}

/// A heading and a button that are both called "Answer".
fn twice() -> [Node; 2] {
    let green = Paint {
        color: Color::rgb(26, 127, 55),
        theme: Some("accept".into()),
    };
    let heading = common::node(1, Role::Heading, "Answer", None);
    let mut button = common::node(2, Role::Button, "Answer", Some(green));
    button.rect.y = 500;
    button.style.as_mut().unwrap().visible = Some(button.rect);
    [heading, button]
}

#[test]
fn a_label_that_is_there_twice() {
    let tree = screen(twice().into());
    for line in [
        "expect \"Answer\"",
        "expect button \"Answer\"",
        "expect heading \"Answer\"",
        "expect not image \"Answer\"",
        "expect button \"Answer\" color = theme.accept",
        "expect heading \"Answer\" background != theme.accept",
        // Both are, so it doesn't matter which one is meant.
        "expect \"Answer\" height = 72",
    ] {
        assert_eq!(judge(&tree, line), Ok(()), "{line}");
    }
    assert_eq!(
        judge(&tree, "expect \"Answer\" background = theme.accept").unwrap_err(),
        "expected \"Answer\" background = theme.accept, but it isn't clear which of the 2 elements called that is meant: \
         heading at 10,20 200x72 has none; button at 10,500 200x72 is so. Say what it is, such as button \"Answer\""
    );
    assert_eq!(
        judge(&tree, "expect \"Answer\" height = 9").unwrap_err(),
        "expected \"Answer\" height = 9, but none of the 2 elements called that is so: \
         heading at 10,20 200x72 has 72; button at 10,500 200x72 has 72"
    );
    assert_eq!(
        judge(&tree, "expect image \"Answer\"").unwrap_err(),
        "expected image \"Answer\", but there is only heading at 10,20 200x72; button at 10,500 200x72"
    );
}

#[test]
fn what_is_covered_comes_last() {
    let [mut heading, button] = twice();
    heading.style.as_mut().unwrap().covered_by = vec![NodeId(9)];
    let tree = screen(vec![heading.clone(), button]);
    let green = "expect \"Answer\" background = theme.accept";
    assert_eq!(judge(&tree, green), Ok(()));
    // But alone it counts.
    let tree = screen(vec![heading]);
    assert!(judge(&tree, green).unwrap_err().ends_with("it has none"));
}

#[test]
fn the_text_of_a_button_is_the_button() {
    let [heading, mut button] = twice();
    button.children = vec![heading];
    let tree = screen(vec![button]);
    let green = "expect \"Answer\" background = theme.accept";
    assert_eq!(judge(&tree, green), Ok(()));
    assert_eq!(judge(&tree, "expect heading \"Answer\""), Ok(()));
}

/// What is asked for after the tree has come.
fn tap(line: &str, tree: Tree) -> Next {
    let mut run = Run::new(read(line).unwrap());
    run.step(Event::Begin);
    let Next::Screen(Window::Phone, ScreenCommand::Tree { style: true }) =
        run.step(Event::Quiet).next
    else {
        panic!("it has to look first");
    };
    run.step(Event::Screen(Ok(ScreenDone::Tree(tree)))).next
}

#[test]
fn tapping_by_role() {
    let tapped = |target| Next::Screen(Window::Phone, ScreenCommand::Tap(target));
    let fails = |next| match next {
        Next::End(Err(failed)) => Failed::to_string(&failed),
        other => panic!("{other:?}"),
    };
    let line = "tap button \"Answer\"";
    let [heading, button] = twice();
    // The label alone wouldn't say which one.
    let both = || screen(twice().into());
    assert_eq!(tap(line, both()), tapped(Target::At { x: 110, y: 536 }));
    // It does here, and then the screen can scroll there.
    let alone = screen(vec![button.clone()]);
    assert_eq!(tap(line, alone), tapped(Target::Label("Answer".into())));

    let said = fails(tap("tap switch \"Answer\"", both()));
    assert!(
        said.contains("expected switch \"Answer\", but there is only heading at"),
        "{said}"
    );
    let said = fails(tap(line, screen(vec![button.clone(), button.clone()])));
    assert!(
        said.contains("2 elements are button \"Answer\". Tap one by its position: "),
        "{said}"
    );
    let mut away = button;
    away.style.as_mut().unwrap().visible = None;
    let said = fails(tap(line, screen(vec![heading, away])));
    assert!(said.contains("covered or scrolled away"), "{said}");

    let mut outside = Outside::new();
    outside.passes("call from mum\ntap button \"Answer\"\nexpect \"00:00\"");
}

#[test]
fn trouble_ends_it() {
    let time = |at, target| {
        Event::World(Ok(WorldDone::Time {
            at: Millis(at),
            target: Millis(target),
            clock: WallTime::new(1_799_046_000_000, 120).unwrap(),
        }))
    };
    let play = |events: Vec<Event>| {
        let mut run = Run::new(read("time +1s").unwrap());
        let mut last = run.step(Event::Begin).next;
        for event in events {
            last = run.step(event).next;
        }
        let Next::End(Err(failed)) = last.clone() else {
            panic!("{last:?}");
        };
        // And it stays like that.
        assert_eq!(run.step(Event::Quiet).next, last);
        failed.to_string()
    };
    let busy = play(vec![Event::Trouble("phone is still working".into())]);
    assert_eq!(busy, "line 1: time +1s -> FAILED: phone is still working");
    assert!(play(vec![Event::Logged]).contains("doesn't answer what was asked: Logged"));
    // A world that goes back, or too far, or somewhere else.
    let back = vec![
        Event::Quiet,
        time(5500, 6000),
        Event::Quiet,
        time(5400, 6000),
    ];
    assert!(
        play(back).contains("the time should go from 5500 to 6000 ms, but the world says 5400")
    );
    assert!(play(vec![Event::Quiet, time(7000, 6000)]).contains("7000 of 6000"));
    let elsewhere = vec![
        Event::Quiet,
        time(5500, 6000),
        Event::Quiet,
        time(5600, 7000),
    ];
    assert!(play(elsewhere).contains("5600 of 7000"));
    // And one that never gets on.
    let mut stuck = vec![Event::Quiet];
    for _ in 0..100_001 {
        stuck.extend([time(5500, 6000), Event::Quiet]);
    }
    assert!(play(stuck).contains("only 500ms of 1s have passed"));
}

#[test]
fn nothing_to_do() {
    let mut run = Run::new([]);
    assert_eq!(run.step(Event::Begin).next, Next::Quiet);
    assert_eq!(run.step(Event::Quiet).next, Next::End(Ok(())));
}

#[test]
fn the_real_clock_cant_be_moved() {
    let mut outside = Outside::with(ClockMode::Real);
    let said = outside.fails("wait \"Mum\"");
    assert!(said.contains("follows the laptop's clock"), "{said}");
}

#[test]
fn a_command_alone_has_no_number() {
    let line = Line::from(Command::from_shell(&["battery", "3"]).unwrap());
    let mut run = Run::new([line]);
    let mut outside = Outside::new();
    let mut event = Event::Begin;
    let mut told = vec![];
    loop {
        let turn = run.step(event);
        told.extend(turn.told.map(|told| told.to_string()));
        if turn.next == Next::End(Ok(())) {
            break;
        }
        event = outside.answer(turn.next);
    }
    assert_eq!(told, ["battery 3 -> battery: 3%"]);
}
