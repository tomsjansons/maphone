//! What was recorded does the same again.
mod common;
use common::Outside;
use device_api::Millis;
use scenario::{Program, Recorder, read};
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
fn skipped_time_is_time_that_passes() {
    for mode in [ClockMode::Manual, ClockMode::Real] {
        let mut outside = Outside::with(mode);
        let (mut recorder, _) = Recorder::new(&outside.watch());
        let by = Millis::secs(60);
        outside.tell(WorldCommand::TimeSkip { by }).unwrap();
        outside.tell(call("mum")).unwrap();
        let told = std::mem::take(&mut outside.told);
        let lines: Vec<_> = told.iter().flat_map(|one| recorder.world(one)).collect();
        assert_eq!(lines, ["time +1m", "call from mum"]);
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
