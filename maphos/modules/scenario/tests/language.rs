//! Text to commands and back, and what is said when it can't be understood.
use device_api::{Device, Millis, PhoneNumber, RequestKind, WallTime};
use scenario::*;
use sim_api::{Fault, FaultKind, FaultOn, OtherSide, SetClock, Target, Who, WorldCommand};

fn one(line: &str) -> Command {
    Command::from_line(line)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .expect("a command")
}

fn problem(line: &str) -> String {
    Command::from_line(line).unwrap_err().to_string()
}

#[track_caller]
fn says(line: &str, parts: &[&str]) {
    let said = problem(line);
    for part in parts {
        assert!(said.contains(part), "{line:?}: {said}");
    }
}

#[track_caller]
fn says_not(line: &str, part: &str) {
    let said = problem(line);
    assert!(!said.contains(part), "{line:?}: {said}");
}

/// Each of these is written the way it comes back.
#[test]
fn everything_comes_back_the_same() {
    for line in [
        "call from mum",
        "call from hidden",
        "call from Jānis",
        "call from +37120000000",
        "call from \"112 (made up)\"",
        "call from *100#",
        "call from \"#31#\"",
        "text from dad \"Kad būsi mājās?\"",
        r#"text from dad "a \"b\" \\ \n\r\t\u{1b} # no comment 😀""#,
        "other side answers",
        "other side hangs up",
        "other side of mum loses line",
        "other side of answers answers",
        "battery 0",
        "charging on",
        "charging off",
        "network none",
        "network slow",
        "network good",
        "network 5g 100",
        "time +10s",
        "time +1d2h3m4s5ms",
        "time skip 1h30m",
        "time +0s",
        "time 09:05",
        "time 2027-01-04 09:05:00",
        "time 2027-01-04 09:05:07 +02:00",
        "time 2027-01-04 09:05:07.008 -11:30",
        "device calls off",
        "device time on",
        "fault calls fails",
        "fault text-send answer-lost 3 times",
        "fault wake-at ignored",
        "no faults",
        "situation",
        "tree",
        "tree --json",
        "tree --style",
        "tree --json --style",
        "screenshot now.png",
        "screenshot \"my picture.png\"",
        "tap \"Answer\"",
        "tap \"10,20\"",
        "tap 10,-20",
        "tap button \"Answer\"",
        "expect button \"Answer\"",
        "expect not text_field \"Answer\"",
        "expect list_item \"enabled\" enabled",
        "expect \"button\" enabled",
        "wait heading \"Ended\" x = 3 within 5s",
        "type \"On my way\"",
        "type \"\"",
        "press power",
        "press enter",
        "press backspace",
        "press tab",
        "press back-tab",
        "press escape",
        "log",
        "kill phone",
        "restart screen",
        "expect \"Answer\"",
        "expect \"off\"",
        "expect off",
        "expect on",
        "expect rules",
        "expect not \"Answer\"",
        "expect \"not\" enabled",
        "expect \"Answer\" disabled",
        "expect \"Answer\" focused",
        "expect \"Answer\" color = theme.accept",
        "expect \"Answer\" background != #1a7f37",
        "expect \"Answer\" text_color = #1a7f3780",
        "expect \"Answer\" border_color = theme.on_accept",
        "expect \"Answer\" height >= 48",
        "expect \"Answer\" x < -5",
        "expect \"Message\" value = \"On my way\"",
        "expect \"Message\" font != \"Inter\"",
        "wait \"Call ended\"",
        "wait \"Call ended\" within 30s",
        "wait off within 1h",
        "wait not \"within\" within 2s",
        "wait \"Answer\" height > 3 within 2s",
        "controls tap \"Anna calls\"",
        "controls expect rules",
    ] {
        assert_eq!(one(line).to_string(), line);
    }
}

#[test]
fn other_ways_to_write_the_same() {
    for (line, same) in [
        ("  battery\t3%   # dying", "battery 3"),
        ("call from \"mum\"", "call from mum"),
        ("tap Answer", "tap \"Answer\""),
        ("expect Answer height>=48", "expect \"Answer\" height >= 48"),
        (
            "expect Answer font-size >=48",
            "expect \"Answer\" font_size >= 48",
        ),
        (
            "expect Answer color=#1A7F37",
            "expect \"Answer\" color = #1a7f37",
        ),
        ("time +90s", "time +1m30s"),
        ("time 2027-01-04 09:05", "time 2027-01-04 09:05:00"),
        ("fault calls fails 1 time", "fault calls fails 1 times"),
        ("wait Ended within 60s", "wait \"Ended\""),
        ("tree --style --json", "tree --json --style"),
        ("tap button Answer", "tap button \"Answer\""),
        ("tap button", "tap \"button\""),
        ("expect TextField Message", "expect text_field \"Message\""),
        ("expect button", "expect \"button\""),
        ("expect button enabled", "expect \"button\" enabled"),
        ("expect button \"enabled\"", "expect button \"enabled\""),
        ("expect button height>=4", "expect \"button\" height >= 4"),
        ("expect not label Ann", "expect not label \"Ann\""),
        ("wait button within 5s", "wait \"button\" within 5s"),
        (r#"type "\u{101}""#, "type \"ā\""),
    ] {
        assert_eq!(one(line).to_string(), same);
    }
}

#[test]
fn what_it_means() {
    let who = || Who::Name("mum".into());
    for (line, command) in [
        ("call from mum", WorldCommand::CallFrom { who: who() }),
        (
            "call from 112",
            WorldCommand::CallFrom {
                who: Who::Number(PhoneNumber::new("112").unwrap()),
            },
        ),
        (
            "other side of mum hangs up",
            WorldCommand::OtherSide {
                who: Some(who()),
                does: OtherSide::HangsUp,
            },
        ),
        (
            "time +1h",
            WorldCommand::TimeBy {
                by: Millis::secs(3600),
            },
        ),
        (
            "time 2027-01-04 09:00 +02:00",
            WorldCommand::SetClock(SetClock::Exactly(
                WallTime::new(1_799_046_000_000, 120).unwrap(),
            )),
        ),
        (
            "fault call-hang-up ignored 2 times",
            WorldCommand::Fault(Fault {
                on: FaultOn::Request(RequestKind::CallHangUp),
                kind: FaultKind::Ignored,
                times: Some(2),
            }),
        ),
        (
            "device calls off",
            WorldCommand::Device {
                device: Device::Calls,
                here: false,
            },
        ),
    ] {
        assert_eq!(one(line), Command::World(command));
    }
}

/// So that a new request can't be forgotten in the language.
#[test]
fn every_request_can_go_wrong() {
    for kind in RequestKind::ALL {
        let command = Command::World(WorldCommand::Fault(Fault {
            on: FaultOn::Request(kind),
            kind: FaultKind::Fails,
            times: None,
        }));
        assert_eq!(one(&command.to_string()), command);
    }
}

#[test]
fn a_file_keeps_the_numbers_of_its_lines() {
    let text = "\u{feff}# mum calls\r\n\r\nbattery 3\r\n  # and\n#also this\ncall from mum\n";
    let lines = read(text).unwrap();
    let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
    assert_eq!(lines, ["line 3: battery 3", "line 6: call from mum"]);
    assert_eq!(read(""), Ok(vec![]));
}

#[test]
fn all_that_is_wrong_is_said_at_once() {
    let problems = read("bttery 3\ncall from mum\nbattery 101\n").unwrap_err();
    let said: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        said,
        [
            "line 1: bttery is no command. Did you mean battery?\n  possible: call, text, other, battery, charging, \
             network, time, device, fault, no, situation, tree, screenshot, tap, type, press, expect, wait, kill, restart, log, controls",
            "line 3: 101 is no number from 0 to 100\n  possible: battery 0..100. For example: battery 3",
        ]
    );
}

#[test]
fn errors_say_what_is_possible() {
    says("Battery 3", &["Did you mean battery?"]);
    says("\"log\"", &["Write log without quotes"]);
    says("dance", &["dance is no command\n", "expect, wait"]);
    says("call mum", &["mum should be from", "call from WHO"]);
    says("call from", &["is missing at the end", "call from mum"]);
    says("text from dad", &["the text is missing", "Kad būsi mājās?"]);
    says(
        "text from dad Kad būsi mājās?",
        &["būsi is too much", "needs quotes"],
    );
    says("text from dad \"\"", &["the text is empty"]);
    let long = format!("text from dad \"{}\"", "ā".repeat(1531));
    says(&long, &["1531 letters", "at most 1530"]);
    says(
        "type \"On my way",
        &["the quote at the end of the text is missing", "type TEXT"],
    );
    says("type “hi”", &["only \" is a quote"]);
    says("type 'hi'", &["only \" is a quote"]);
    says("type \"a\"b\"", &["a blank is missing after \"a\"", "\\\""]);
    says("type a\"b", &["quote in the middle of a\"b"]);
    says("type \"\\x\"", &["\\x means nothing", "\\n"]);
    says("type \"\\u{d800}\"", &["\\u needs the number of a letter"]);
    says(
        "battery 3 #low",
        &["#low is too much", "a blank behind its #"],
    );
    says(
        "network 6g 3",
        &["6g is no network", "network none|slow|good"],
    );
    says("network 4g", &["the number is missing"]);
    says("charging yes", &["yes is no state", "on, off"]);
    says(
        "device call off",
        &["Did you mean calls?", "battery, network, time"],
    );
    says(
        "fault call-strat fails",
        &["Did you mean call-start?", "wake-at"],
    );
    says("fault calls broken", &["fails, ignored, answer-lost"]);
    says("fault calls fails often", &["often is no number"]);
    says("other side of mum", &["the deed is missing", "hangs up"]);
    says("other side hangs", &["up is missing"]);
    says("time 10s", &["time +10s to let it pass", "time 14:30"]);
    says("time -10s", &["can't go back"]);
    says("time +10", &["10 is no length of time, such as 10s"]);
    says("time +99999999999999999999d", &["is no length of time"]);
    says("time 24:00", &["24:00 is no time of day"]);
    says("time 9:00", &["9:00 is no time of day, such as 14:30"]);
    says("time 14:30:10", &["need a date in front"]);
    says(
        "time 2027-02-30 10:00",
        &["there is no such day: 2027-02-30"],
    );
    says("time 2027-01-04 10:00 +15:00", &["at most 14 hours"]);
    says("tree --styl", &["--styl is too much", "--style"]);
    says("tap", &["the label or position is missing"]);
    says("kill", &["the program is missing", "world, phone, screen"]);
    says("press", &["the key is missing", "back-tab"]);
    says("press powr", &["powr is no key. Did you mean power?"]);
    // Words that no scenario has. None of them is a slip of the pen.
    for (word, why) in [
        ("stop", "ends by itself after its last line"),
        ("exit", "ends by itself after its last line"),
        ("quit", "ends by itself after its last line"),
        ("start", "only of the program sim"),
        ("record", "only of the program sim"),
        ("shell", "only of the program sim"),
        ("sim battery 3", "without sim in front"),
    ] {
        says(word, &[why, "possible: call, text"]);
        says_not(word, "Did you mean");
    }
    // Half of its letters are others, so that wasn't meant.
    says_not("halt", "Did you mean");
    says("tap 10 20", &["20 is too much", "tap X,Y"]);
    says(
        "expect",
        &["what to look for is missing", "TEXT enabled|disabled"],
    );
    says(
        "expect Call ended",
        &["ended is no field", "A text of several words needs quotes"],
    );
    says("expect \"Answer\" heigth >= 48", &["Did you mean height?"]);
    says("expect \"Answer\" enable", &["Did you mean enabled?"]);
    says(
        "expect \"Answer\" height 48",
        &["height needs a comparison"],
    );
    // Nothing was taken away from a file.
    says_not("expect \"Answer\" height 48", "In a shell");
    let shell = Command::from_shell(&["expect", "Answer", "height", "48"]);
    let said = shell.unwrap_err().to_string();
    assert!(said.contains("In a shell, put it in quotes"), "{said}");
    for (sign, meant) in [
        ("=>", ">="),
        ("==", "="),
        ("=<", "<="),
        ("<>", "!="),
        ("=!", "!="),
    ] {
        for blank in ["", " "] {
            let line = format!("expect \"Answer\" height{blank}{sign}{blank}48");
            let why = format!("{sign} is no comparison. Did you mean {meant}?");
            says(&line, &[&why]);
        }
    }
    says(
        "expect \"A\" color == theme.accept",
        &["== is no comparison"],
    );
    says("expect \"A\" height ><= 4", &["><= is no comparison\n"]);
    // The hint about quotes, only where a text without them comes right before.
    for line in [
        "tap Hang up",
        "type On my way",
        "text from dad On my way",
        "call from Big Bob",
        "screenshot my picture.png",
        "expect Call ended height = 3",
        "wait Call ended",
    ] {
        says(line, &["A text of several words needs quotes"]);
    }
    for line in [
        "battery 3 4",
        "log all",
        "tap \"Hang\" up",
        "tap 3,4 5",
        "expect Answer color = green",
        "expect Answer height = tall",
        "expect Answer heigth = 3",
        "expect Answer enabled now",
        "expect \"Call\" ended",
        "expect off now",
    ] {
        says_not(line, "needs quotes");
    }
    for line in ["expect \"Answer\" visible", "expect Answer hidden"] {
        says(line, &["is no field", "text"]);
        says_not(line, "Did you mean");
        says_not(line, "needs quotes");
    }
    says(
        "expect \"Answer\" height >= tall",
        &["tall is no whole number", "100 %"],
    );
    says(
        "expect \"Answer\" color = green",
        &["green is no colour", "theme.accept"],
    );
    says(
        "expect \"Answer\" color > theme.accept",
        &["can't be more or less"],
    );
    says(
        "expect \"Answer\" color =",
        &["the value for color is missing"],
    );
    says("expect not \"Answer\" enabled", &["TEXT disabled"]);
    says("wait \"Ended\" 30s", &["30s is no field", "within LENGTH"]);
    says("wait \"Ended\" within", &["the length of time is missing"]);
    says("controls battery 3", &["not \"battery\"", "controls tree|"]);
}

#[test]
fn words_from_a_shell() {
    let shell = |words: &[&str]| Command::from_shell(words).map(|command| command.to_string());
    for (words, line) in [
        (
            &["text", "from", "dad", "Kad būsi mājās?"][..],
            "text from dad \"Kad būsi mājās?\"",
        ),
        (&["call", "from", "#31#"], "call from \"#31#\""),
        (&["tap", "#1"], "tap \"#1\""),
        (&["expect", "off"], "expect off"),
        (&["expect", "\"off\""], "expect \"off\""),
        (
            &["expect", "Call ended", "height", ">=", "48"],
            "expect \"Call ended\" height >= 48",
        ),
        (
            &["expect \"Answer\" height >= 48"],
            "expect \"Answer\" height >= 48",
        ),
        (&["type", ""], "type \"\""),
        (&["type", "say \"hi\""], r#"type "say \"hi\"""#),
        (&["log"], "log"),
    ] {
        assert_eq!(shell(words).as_deref(), Ok(line));
    }
    assert!(
        shell(&[])
            .unwrap_err()
            .wrong
            .contains("there is no command")
    );
    assert!(shell(&["# only a comment"]).is_err());
}

#[test]
fn the_guide_is_right() {
    let readme = include_str!("../README.md");
    for usage in GUIDE {
        let command = one(usage.example);
        assert!(usage.how.starts_with(usage.begins), "{usage:?}");
        assert!(usage.example.starts_with(usage.begins), "{usage:?}");
        let example = command.to_string();
        assert!(
            readme.contains(&format!("`{example}`")),
            "{example} isn't in the README"
        );
    }
}

#[test]
fn a_position_is_only_one_without_quotes() {
    let tap = |target| Command::Screen(Window::Phone, Act::Tap(target));
    assert_eq!(one("tap 1,2"), tap(Target::At { x: 1, y: 2 }));
    assert_eq!(one("tap \"1,2\""), tap(Target::Label("1,2".into())));
}
