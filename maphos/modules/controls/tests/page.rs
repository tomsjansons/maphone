//! What the controls say, and what each button asks of the world.
#![allow(clippy::cloned_ref_to_slice_refs)] // `[request.clone()]` reads better.
use controls::Controls;
use device_api::*;
use screen_program::{Event, Program, Reply};
use sim_api::*;
use std::fs;
use std::path::Path;
use ui::{Picture, Screen, Theme, Ui};

/// How a new world is.
fn quiet() -> Situation {
    Situation {
        at: Millis(0),
        mode: ClockMode::Manual,
        clock: WallTime::new(1_799_046_000_000, 120).unwrap(),
        battery: Battery {
            level: Percent::new(80).unwrap(),
            charging: false,
        },
        network: Network::On {
            kind: NetworkKind::G4,
            strength: Percent::new(90).unwrap(),
        },
        missing: vec![],
        calls: vec![],
        texts_waiting: 0,
        faults: vec![],
        phones: 1,
        people: world::people(),
    }
}

fn live(id: u64, with: &str, number: Option<&str>, state: CallState) -> Live {
    Live {
        with: with.into(),
        call: Call {
            id: CallId(id),
            number: number.map(|number| PhoneNumber::new(number).unwrap()),
            direction: if state.is_going_out() {
                Direction::Out
            } else {
                Direction::In
            },
            state,
        },
    }
}

fn busy() -> Situation {
    Situation {
        calls: vec![
            live(1, "Anna", Some("+99900000001"), CallState::RingingThere),
            live(2, "a hidden number", None, CallState::RingingHere),
        ],
        missing: vec![Device::Texts],
        texts_waiting: 2,
        phones: 0,
        faults: vec![Fault {
            on: FaultOn::Request(RequestKind::CallStart),
            kind: FaultKind::Fails,
            times: Some(1),
        }],
        ..quiet()
    }
}

struct Test(Program<Controls>);

impl Test {
    fn on(screen: Screen, now: Situation) -> Self {
        let mut test = Self(Program::new(Ui::new(), Controls::default(), screen));
        assert_eq!(test.0.step(Event::Connected), [WorldCommand::Watch]);
        test.show(now);
        test
    }

    fn new(now: Situation) -> Self {
        Self::on(Screen::A30, now)
    }

    fn show(&mut self, now: Situation) {
        let report = WorldReport::Situation(now);
        assert_eq!(self.0.step(Event::Reported(report)), []);
    }

    fn command(&mut self, command: ScreenCommand) -> Result<Vec<WorldCommand>, ScreenProblem> {
        match self.0.command(command) {
            (Reply::Say(done), outcome) => done.map(|_| outcome.requests),
            (Reply::Write { .. }, _) => panic!("no picture was asked for"),
        }
    }

    #[track_caller]
    fn tap(&mut self, label: &str) -> Vec<WorldCommand> {
        let tap = ScreenCommand::Tap(Target::Label(label.into()));
        self.command(tap).unwrap_or_else(|why| panic!("{why}"))
    }

    fn labels(&self) -> Vec<String> {
        let tree = self.0.frame().tree(false);
        let nodes = tree.nodes().into_iter().map(|(_, node)| node.label.clone());
        nodes.filter(|label| !label.is_empty()).collect()
    }

    #[track_caller]
    fn sees(&self, labels: &[&str]) {
        let all = self.labels();
        for label in labels {
            assert!(all.iter().any(|one| one == label), "no {label:?}: {all:#?}");
        }
    }

    /// As it would be written in a scenario.
    #[track_caller]
    fn says(&mut self, label: &str, line: &str) {
        let said: Vec<String> = self
            .tap(label)
            .into_iter()
            .map(|command| scenario::Command::World(command).to_string())
            .collect();
        assert_eq!(said, [line], "{label}");
    }
}

#[test]
fn each_button_is_a_command() {
    let mut test = Test::new(quiet());
    for (label, line) in [
        ("Anna calls", "call from Anna"),
        ("112 (made up) calls", "call from \"112 (made up)\""),
        ("A hidden number calls", "call from hidden"),
        ("+10 s", "# time skips 10s"),
        ("+1 day", "# time skips 1d"),
        ("Battery -10", "battery 70"),
        ("Battery +1", "battery 81"),
        ("Charging", "charging on"),
        ("Network none", "network none"),
        ("Network slow", "network slow"),
        ("Network good", "network good"),
        ("Device calls", "device calls off"),
        ("Fault texts", "fault texts fails 1 times"),
        ("Fault call-answer", "fault call-answer fails 1 times"),
    ] {
        test.says(label, line);
    }
    assert_eq!(test.tap("Answers are lost"), []);
    assert_eq!(test.tap("Only once"), []);
    test.says("Fault wake-at", "fault wake-at answer-lost");

    test.show(busy());
    test.sees(&[
        "call 1 with Anna: ringing there",
        "Texts on their way: 2",
        "Phones connected: 0",
        "requests CallStart fail, 1 more times",
    ]);
    for (label, line) in [
        ("Anna answers", "other side of Anna answers"),
        ("Anna hangs up", "other side of Anna hangs up"),
        ("a hidden number hangs up", "other side of hidden hangs up"),
        (
            "Line to a hidden number lost",
            "other side of hidden loses line",
        ),
        ("Device texts", "device texts on"),
        ("No faults", "no faults"),
    ] {
        test.says(label, line);
    }
    // A call that wasn't answered has no line yet, and one that comes in can only be answered here.
    let labels = test.labels();
    for not in ["Line to Anna lost", "a hidden number answers"] {
        assert!(!labels.iter().any(|label| label == not));
    }
}

#[test]
fn texts() {
    let mut test = Test::new(quiet());
    let tap = ScreenCommand::Tap(Target::Label("Dad texts".into()));
    assert!(matches!(
        test.command(tap),
        Err(ScreenProblem::Disabled { .. })
    ));
    test.tap("Text");
    let text = "Kad būsi mājās?".to_string();
    test.command(ScreenCommand::Type { text }).unwrap();
    let asked = test.tap("Dad texts");
    let [request @ WorldCommand::TextFrom { .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    // It stays if it didn't work.
    let mut answer = |answer| {
        let request = request.clone();
        assert_eq!(test.0.step(Event::Answered { request, answer }), []);
        test.labels()
    };
    let labels = answer(Err(WorldProblem::TooManyTexts));
    let said = "That didn't work: too many texts are on their way already";
    assert!(labels.iter().any(|label| label == said));
    test.says("Dad texts", "text from Dad \"Kad būsi mājās?\"");
    assert!(!test.labels().iter().any(|label| label == said));
    let (request, from) = (request.clone(), "Dad".into());
    let answer = Ok(WorldDone::TextWaits { from });
    assert_eq!(test.0.step(Event::Answered { request, answer }), []);
    let tap = ScreenCommand::Tap(Target::Label("Dad texts".into()));
    assert!(test.command(tap).is_err());
}

/// What is shown may be old, so the world is asked first.
#[test]
fn the_clock_is_set_from_what_it_is_now() {
    let mut test = Test::new(quiet());
    test.sees(&["2027-01-04 09:00:00"]);
    let request = WorldCommand::Situation;
    assert_eq!(test.tap("Clock -1 hour"), [request.clone()]);
    let now = Situation {
        clock: quiet().clock.plus(Millis(61_001)),
        mode: ClockMode::Real,
        ..quiet()
    };
    let answer = Ok(WorldDone::Situation(now.clone()));
    let asked = test.0.step(Event::Answered { request, answer });
    let to = WallTime::new(now.clock.utc_ms() - 3_600_000, 120).unwrap();
    assert_eq!(asked, [WorldCommand::SetClock(SetClock::Exactly(to))]);
    test.sees(&["2027-01-04 09:01"]);
}

#[test]
fn without_a_world() {
    let mut test = Test::new(quiet());
    assert_eq!(test.0.step(Event::Lost), []);
    test.sees(&["No connection"]);
    assert!(!test.labels().iter().any(|label| label == "Anna calls"));
}

/// All rules hold, in each size and theme. With `PICTURES=<folder>` they are also drawn into it.
#[test]
fn on_every_screen() {
    let folder = std::env::var_os("PICTURES");
    // As the window begins, and one that somebody has made wide or small.
    let window = |width, height| Screen {
        width,
        height,
        scale: 100,
        ..Screen::A30
    };
    for (size, screen) in [
        ("a30", Screen::A30),
        ("modern", Screen::MODERN),
        ("window", window(440, 900)),
        ("wide", window(1600, 1000)),
        ("small", window(330, 300)),
    ] {
        for (theme, colours) in [("light", Theme::LIGHT), ("dark", Theme::DARK)] {
            for (name, now) in [("quiet", quiet()), ("busy", busy())] {
                let mut test = Test::on(screen.theme(colours), now);
                assert_eq!(test.0.frame().violations(), [], "{name} {size} {theme}");
                if let Some(folder) = &folder {
                    let file = Path::new(folder).join(format!("{name}-{size}-{theme}.png"));
                    fs::write(file, test.0.picture().png()).unwrap();
                }
            }
        }
    }
}

fn read(file: &[u8]) -> Picture {
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder.read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgb).unwrap();
    let rgba = rgb.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]);
    Picture {
        width: info.width,
        height: info.height,
        rgba: rgba.collect(),
    }
}

/// To store a new one: `RENEW_PICTURES=1 cargo test -p controls --test page`, then look at it before the commit.
#[test]
fn a_stored_picture() {
    let small = Screen {
        width: 270,
        height: 566,
        scale: 75,
        ..Screen::A30
    };
    let picture = Test::on(small, busy()).0.picture();
    let stored = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures/busy-light.png");
    if std::env::var_os("RENEW_PICTURES").is_some() {
        fs::write(&stored, picture.png()).unwrap();
        return;
    }
    if fs::read(&stored).is_ok_and(|file| read(&file) == picture) {
        return;
    }
    let new = Path::new(env!("CARGO_TARGET_TMPDIR")).join("busy-light.png");
    fs::write(&new, picture.png()).unwrap();
    panic!(
        "the picture has changed.\n  stored: {}\n  now:    {}",
        stored.display(),
        new.display()
    );
}
