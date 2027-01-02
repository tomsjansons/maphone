//! What was recorded does the same again.
mod common;
use common::Outside;
use device_api::Millis;
use scenario::{Heard, Program, Recorder, Recording, ToDo, read};
use sim_api::*;
use world::Event;

fn without_comments(lines: &[String]) -> Vec<&str> {
    let lines = lines.iter().map(String::as_str);
    lines.filter(|line| !line.starts_with('#')).collect()
}

#[test]
fn a_scenario_comes_back() {
    let mut outside = Outside::new();
    let (mut recorder, mut lines) = Recorder::new(&outside.watch());
    assert_eq!(
        without_comments(&lines),
        [
            "battery 80",
            "charging off",
            "network 4g 90",
            "time 2027-01-04 09:00:00 +02:00"
        ]
    );
    let begin = lines.len();
    // A tap comes from the screen, the rest from the world.
    for line in [
        "call from mum",
        "text from dad \"Kad būsi mājās?\"",
        "tap \"Answer\"",
        "time +10s",
        "expect \"00:10\"",
        "time +5s",
        "other side hangs up",
        "situation",
        "battery 0",
    ] {
        outside.passes(line);
        for report in std::mem::take(&mut outside.told) {
            lines.extend(recorder.world(&report));
        }
        if line.starts_with("tap") {
            let tap = ScreenReport::Tapped(Target::Label("Answer".into()));
            lines.extend(recorder.screen(&tap, None));
        }
    }
    lines.extend(recorder.finish(None));
    assert_eq!(
        lines[begin..],
        [
            "call from mum",
            "text from dad \"Kad būsi mājās?\"",
            "tap \"Answer\"",
            "time +10s",
            "time +5s",
            "other side hangs up",
            "battery 0"
        ]
    );
    let mut again = Outside::new();
    again.passes(&lines.join("\n"));
    assert_eq!(again.situation(), outside.situation());
    assert_eq!(again.tree(), outside.tree());
}

#[test]
fn what_comes_in_between_cuts_a_wait() {
    let mut outside = Outside::new();
    let (mut recorder, lines) = Recorder::new(&outside.watch());
    let begin = lines.len();
    let mut lines = lines;
    outside.tell(call("mum")).unwrap();
    // Mum gives up after 45 seconds, and there somebody clicks.
    let by = Millis::secs(60);
    outside.tell(WorldCommand::TimeBy { by }).unwrap();
    outside.tell(call("anna")).unwrap();
    outside.tell(WorldCommand::TimeTo { at: by }).unwrap();
    for report in &outside.told {
        lines.extend(recorder.world(report));
    }
    assert_eq!(
        lines[begin..],
        ["call from mum", "time +45s", "call from anna", "time +15s"]
    );
}

fn call(who: &str) -> WorldCommand {
    WorldCommand::CallFrom {
        who: Who::from_word(who),
    }
}

#[test]
fn skipped_time_is_skipped_again() {
    for mode in [ClockMode::Manual, ClockMode::Real] {
        let mut outside = Outside::with(mode);
        let (mut recorder, _) = Recorder::new(&outside.watch());
        let by = Millis::secs(60);
        outside.tell(WorldCommand::TimeSkip { by }).unwrap();
        outside.tell(call("mum")).unwrap();
        let told = std::mem::take(&mut outside.told);
        let lines: Vec<_> = told.iter().flat_map(|one| recorder.world(one)).collect();
        assert_eq!(lines, ["time skip 1m", "call from mum"]);
    }
}

#[test]
fn with_the_real_clock_time_becomes_lines() {
    let mut outside = Outside::with(ClockMode::Real);
    outside.event(Event::Tick { at: Millis(700) });
    let (mut recorder, mut lines) = Recorder::new(&outside.watch());
    let begin = lines.len();
    outside.event(Event::Tick { at: Millis(2000) });
    outside.tell(call("mum")).unwrap();
    for report in std::mem::take(&mut outside.told) {
        lines.extend(recorder.world(&report));
    }
    let typed = |text: &str| ScreenReport::Typed { text: text.into() };
    for (report, at) in [
        (ScreenReport::Tapped(Target::At { x: 3, y: 4 }), 3500),
        (typed("č"), 4000),
        (typed("au"), 4200),
        (ScreenReport::Pressed(Key::Backspace), 4300),
        (ScreenReport::Tapped(Target::Label("Send".into())), 5000),
        (ScreenReport::Pressed(Key::Power), 5000),
    ] {
        lines.extend(recorder.screen(&report, Some(Millis(at))));
    }
    lines.extend(recorder.finish(Some(Millis(6000))));
    assert_eq!(
        lines[begin..],
        [
            "time +1s300ms",
            "call from mum",
            "time +1s500ms",
            "tap 3,4",
            "time +500ms",
            "type \"čau\"",
            "time +300ms",
            "press backspace",
            "time +700ms",
            "tap \"Send\"",
            "press power",
            "time +1s",
        ]
    );
}

/// Nobody can tap that again, and the line for it couldn't be read.
#[test]
fn a_tap_on_something_without_a_label() {
    let (mut recorder, _) = Recorder::new(&Outside::new().situation());
    let tap = |target| ScreenReport::Tapped(target);
    let lines = recorder.screen(&tap(Target::Label("".into())), Some(Millis(500)));
    assert_eq!(lines[0], "time +500ms");
    assert!(lines[1].starts_with("# Something without a label was tapped here"));
    assert_eq!(read(&lines.join("\n")).unwrap().len(), 1);
    // This is how the screen should say it.
    let lines = recorder.screen(&tap(Target::At { x: 3, y: 4 }), None);
    assert_eq!(lines, ["tap 3,4"]);
}

#[test]
fn programs_that_go_and_come_back() {
    let mut outside = Outside::new();
    let mut now = outside.watch();
    let (mut recorder, _) = Recorder::new(&now);
    let mut phones = |recorder: &mut Recorder, phones| {
        now.phones = phones;
        recorder.world(&WorldReport::Situation(now.clone()))
    };
    assert_eq!(phones(&mut recorder, 1), [""; 0]);
    assert_eq!(phones(&mut recorder, 0), ["kill phone"]);
    assert_eq!(phones(&mut recorder, 1), ["restart phone"]);
    assert_eq!(recorder.gone(Program::Screen), ["kill screen"]);
    assert_eq!(recorder.screen_back(), ["restart screen"]);
    let typed = ScreenReport::Typed { text: "a".into() };
    recorder.screen(&typed, Some(Millis(3000)));
    assert_eq!(recorder.gone(Program::World), ["type \"a\"", "kill world"]);
    // A new one begins at 0, and the phone finds it a moment later. Nobody has started the phone again for that.
    let mut new = Outside::new().situation();
    new.phones = 0;
    assert_eq!(recorder.world_back(&new), ["restart world"]);
    assert_eq!(phones(&mut recorder, 1), [""; 0]);
    assert_eq!(recorder.finish(Some(Millis(2000))), ["time +2s"]);
}

#[test]
fn it_begins_with_how_it_was() {
    let mut outside = Outside::new();
    outside.passes(
        "device texts off\nfault call-start fails 2 times\ncharging on\nnetwork none\ntime 23:59\n",
    );
    let before = outside.watch();
    let (_, lines) = Recorder::new(&before);
    let mut again = Outside::new();
    again.passes(&lines.join("\n"));
    assert_eq!(again.situation(), before);

    // What can't be brought back is said.
    let mut outside = Outside::new();
    outside.passes("call from mum");
    let (_, lines) = Recorder::new(&outside.watch());
    assert!(lines.contains(&"# There was a call with Mum already. It isn't in here.".into()));
    assert!(read(&lines.join("\n")).is_ok());
}

/// As the shell hands it over: the world and the screen have answered, and the lines so far are left out.
fn recording(now: &Situation) -> (Recording, usize) {
    let mut recording = Recording::new();
    let mut hear = |heard| recording.step(Millis(1000), heard).unwrap();
    assert_eq!(hear(Heard::ScreenOpened), Some(ToDo::Watch));
    assert_eq!(hear(Heard::ScreenAnswered(Ok(ScreenDone::Watching))), None);
    assert_eq!(hear(Heard::WorldOpened), Some(ToDo::Watch));
    let answer = Heard::WorldAnswered(Ok(WorldDone::Situation(now.clone())));
    assert_eq!(hear(answer), Some(ToDo::Write));
    assert!(recording.is_ready());
    let begin = recording.text(None).lines().count();
    (recording, begin)
}

fn lines(recording: &Recording, begin: usize, end: Option<u64>) -> Vec<String> {
    let text = recording.text(end.map(Millis));
    text.lines().skip(begin).map(String::from).collect()
}

/// A screen that goes before it has answered was never there, and one that goes twice has gone once.
#[test]
fn only_what_was_there_can_go() {
    let now = Outside::new().situation();
    let mut early = Recording::new();
    early.step(Millis(0), Heard::ScreenOpened).unwrap();
    early.step(Millis(0), Heard::WorldOpened).unwrap();
    let answer = || Heard::WorldAnswered(Ok(WorldDone::Situation(now.clone())));
    assert_eq!(early.step(Millis(0), answer()), Ok(None));
    assert_eq!(early.step(Millis(0), Heard::ScreenClosed), Ok(None));
    assert!(!early.is_ready() && !early.text(None).contains("kill"));
    // The same if it has answered, but the world has not yet.
    let mut early = Recording::new();
    let there = || Heard::ScreenAnswered(Ok(ScreenDone::Watching));
    for heard in [there(), Heard::ScreenClosed, answer(), there()] {
        early.step(Millis(0), heard).unwrap();
    }
    assert!(early.is_ready() && !early.text(None).contains("restart"));

    let (mut recording, begin) = recording(&now);
    for heard in [
        Heard::ScreenClosed,
        Heard::ScreenOpened,
        Heard::ScreenClosed,
        Heard::ScreenReported(ScreenReport::Pressed(Key::Tab)),
        Heard::ScreenOpened,
        Heard::ScreenAnswered(Ok(ScreenDone::Watching)),
        Heard::WorldClosed,
        Heard::WorldOpened,
        Heard::WorldClosed,
        Heard::WorldReported(WorldReport::Situation(now.clone())),
        Heard::WorldOpened,
        answer(),
    ] {
        recording.step(Millis(2000), heard).unwrap();
    }
    assert_eq!(
        lines(&recording, begin, Some(3000)),
        [
            "kill screen",
            "restart screen",
            "kill world",
            "restart world"
        ]
    );
}

/// Without a world nobody can let time pass, so such a line could not be played.
#[test]
fn no_time_passes_while_the_world_is_gone() {
    let mut now = Outside::with(ClockMode::Real).situation();
    now.at = Millis(500);
    let (mut recording, begin) = recording(&now);
    let mut hear = |at, heard| _ = recording.step(Millis(at), heard).unwrap();
    let press = || Heard::ScreenReported(ScreenReport::Pressed(Key::Tab));
    hear(1200, press());
    hear(1300, Heard::WorldClosed);
    hear(4000, press());
    assert_eq!(
        lines(&recording, begin, Some(5000)),
        ["time +200ms", "press tab", "kill world", "press tab"]
    );
    now.at = Millis(0);
    let answer = Heard::WorldAnswered(Ok(WorldDone::Situation(now)));
    recording.step(Millis(6000), answer).unwrap();
    recording.step(Millis(6100), press()).unwrap();
    assert_eq!(
        lines(&recording, begin + 4, Some(6300)),
        ["restart world", "time +100ms", "press tab", "time +200ms"]
    );
}

/// Somebody skips a minute in the controls, and what is tapped then is after it.
#[test]
fn a_tap_after_skipped_time_is_after_it() {
    let now = Outside::with(ClockMode::Real).situation();
    let (mut recording, begin) = recording(&now);
    let later = Millis::secs(60);
    let skipped = WorldReport::Did {
        at: Millis(0),
        command: WorldCommand::TimeSkip { by: later },
        done: WorldDone::Time {
            at: later,
            target: later,
            clock: now.clock,
        },
    };
    let mut hear = |at, heard| _ = recording.step(Millis(at), heard).unwrap();
    hear(1000, Heard::WorldReported(skipped));
    hear(1300, Heard::ScreenReported(ScreenReport::Pressed(Key::Tab)));
    assert_eq!(
        lines(&recording, begin, None),
        ["time skip 1m", "time +300ms", "press tab"]
    );
}

#[test]
fn who_does_not_let_itself_be_watched_is_named() {
    let hear = |heard| Recording::new().step(Millis(0), heard).unwrap_err();
    let world = hear(Heard::WorldAnswered(Ok(WorldDone::Faults(vec![]))));
    assert!(world.contains("the world doesn't let"), "{world}");
    let screen = hear(Heard::ScreenAnswered(Err(ScreenProblem::Off)));
    assert!(screen.contains("the screen doesn't let"), "{screen}");
}
