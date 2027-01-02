//! `world`, `phone` and `test-screen` as programs. Each test has its own folder, and they run at the same time.
//!
//! The time is made up, and nothing here sleeps: each command ends when all is quiet. What comes by itself a moment later, such as
//! noticing that a program was killed, is asked for until it is there, with a limit that only a failure reaches.
use device_api::*;
use sim_api::*;
use std::fs;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use wire::Running;
use wire::shell::{Caller, Instance, Quiet};

const LIMIT: Duration = Duration::from_secs(10);

/// Who should run, with the sockets each listens on. The last one is asked.
const PROGRAMS: [(&str, &[&str]); 3] = [
    ("world", &["device", "world"]),
    ("phone", &["phone"]),
    ("test-screen", &["screen"]),
];

struct Program(Child);

/// As with `kill -9`: it can't tidy up.
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct All {
    instance: Instance,
    running: [Option<Program>; 3],
}

impl Drop for All {
    fn drop(&mut self) {
        self.running = [None, None, None];
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(self.instance.folder());
        }
    }
}

fn place(name: &str) -> usize {
    let mut programs = PROGRAMS.iter();
    programs.position(|(program, _)| *program == name).unwrap()
}

impl All {
    fn nothing() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = format!("screen-world-{}-{n}", std::process::id());
        let instance = Instance::open(std::env::temp_dir().join(folder)).unwrap();
        // As `world --contacts` prints them.
        let people = serde_json::to_vec(&world::people()).unwrap();
        fs::write(instance.data().join("contacts.json"), people).unwrap();
        Self {
            instance,
            running: [None, None, None],
        }
    }

    fn start() -> Self {
        let mut all = Self::nothing();
        for (name, _) in PROGRAMS {
            all.run(name);
        }
        all.quiet();
        all
    }

    fn spawn(&self, name: &str) -> Program {
        let mut command = Command::new(env!("CARGO_BIN_EXE_screen-world"));
        command.arg0(name).arg("--instance");
        Program(command.arg(self.instance.folder()).spawn().unwrap())
    }

    fn run(&mut self, name: &str) {
        self.running[place(name)] = Some(self.spawn(name));
    }

    fn kill(&mut self, name: &str) {
        self.running[place(name)] = None;
    }

    fn quiet(&self) {
        let programs = PROGRAMS.iter().zip(&self.running);
        let programs = programs.filter(|(_, running)| running.is_some());
        let programs = programs.map(|((name, sockets), _)| {
            let socket = self.instance.socket(sockets.last().unwrap());
            (Running::new(name, sockets), socket)
        });
        if let Err(busy) = Quiet::new("test", programs).wait(LIMIT) {
            panic!("{busy:?}");
        }
    }

    fn world(&self, command: WorldCommand) -> WorldDone {
        let mut sim = Caller::connect("test", &self.instance.socket("world"), LIMIT).unwrap();
        let done = sim.ask::<WorldProtocol>(command, LIMIT).unwrap();
        self.quiet();
        done.unwrap()
    }

    fn screen(&self) -> Caller {
        Caller::connect("test", &self.instance.socket("screen"), LIMIT).unwrap()
    }

    fn try_screen(&self, command: ScreenCommand) -> Result<ScreenDone, ScreenProblem> {
        let done = self.screen().ask::<ScreenProtocol>(command, LIMIT).unwrap();
        self.quiet();
        done
    }

    fn do_it(&self, command: ScreenCommand) -> ScreenDone {
        let done = self.try_screen(command);
        done.unwrap_or_else(|why| panic!("{why}"))
    }

    fn tap(&self, label: &str) {
        self.do_it(ScreenCommand::Tap(Target::Label(label.into())));
    }

    fn type_text(&self, text: &str) {
        self.do_it(ScreenCommand::Type { text: text.into() });
    }

    fn tree(&self) -> Tree {
        match self.do_it(ScreenCommand::Tree { style: false }) {
            ScreenDone::Tree(tree) => tree,
            other => panic!("{other}"),
        }
    }

    /// Fails unless all of these are on the screen now, and no rule is broken.
    fn sees(&self, labels: &[&str]) {
        let tree = self.tree();
        for label in labels {
            assert!(!tree.labelled(label).is_empty(), "no {label:?} on {tree}");
        }
        let rules = self.do_it(ScreenCommand::Rules);
        assert_eq!(rules, ScreenDone::Rules(vec![]));
    }

    fn sees_not(&self, label: &str) {
        let tree = self.tree();
        assert!(tree.labelled(label).is_empty(), "{label:?} on {tree}");
    }

    /// For what comes by itself a moment later.
    fn until(&self, label: &str) {
        let end = Instant::now() + LIMIT;
        let mut screen = self.screen();
        let command = ScreenCommand::Tree { style: false };
        loop {
            let done = screen.ask::<ScreenProtocol>(command.clone(), LIMIT);
            let Ok(Ok(ScreenDone::Tree(tree))) = done else {
                panic!("{done:?}");
            };
            if !tree.labelled(label).is_empty() {
                return;
            }
            assert!(Instant::now() < end, "never {label:?}, but {tree}");
        }
    }

    /// Time passes, as `sim time` does it.
    fn secs(&self, secs: u64) {
        let by = Millis::secs(secs);
        let mut done = self.world(WorldCommand::TimeBy { by });
        loop {
            match done {
                WorldDone::Time { at, target, .. } if at == target => return,
                WorldDone::Time { target, .. } => {
                    done = self.world(WorldCommand::TimeTo { at: target });
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn call_from(&self, who: &str) {
        let who = Who::from_word(who);
        self.world(WorldCommand::CallFrom { who });
    }

    fn text_from(&self, who: &str, body: &str) {
        self.world(WorldCommand::TextFrom {
            who: Who::from_word(who),
            body: body.into(),
        });
    }

    fn battery(&self, level: u8) {
        let level = Percent::new(level).unwrap();
        self.world(WorldCommand::Battery { level });
    }

    fn power(&self) {
        self.do_it(ScreenCommand::Press(Key::Power));
    }
}

#[test]
fn anna_calls() {
    let all = All::start();
    all.sees(&["Contacts", "Anna", "Call Anna"]);
    all.call_from("anna");
    all.sees(&["Anna", "Ringing here", "Refuse", "Answer"]);
    all.tap("Answer");
    all.sees(&["Anna", "Active", "00:00"]);
    all.secs(10);
    all.sees(&["00:10"]);
    all.tap("Hang up");
    all.sees(&["Call ended", "Anna", "Hung up here", "00:10"]);
    all.tap("Close");
    all.sees(&["Contacts"]);
}

/// The scenario from the roadmap, and then on again.
#[test]
fn mum_dad_and_the_battery() {
    let all = All::start();
    all.battery(3);
    all.call_from("mum");
    all.text_from("dad", "Kad būsi mājās?");
    all.sees(&["3 %", "Mum", "Answer", "1 unread text"]);
    all.tap("Answer");
    all.secs(10);
    all.sees(&["00:10"]);
    all.battery(0);
    let tree = all.tree();
    assert!(!tree.on && tree.root.children.is_empty());

    // Nothing but the power button, and that only with some power.
    all.power();
    assert!(!all.tree().on);
    all.battery(5);
    let tap = Target::At { x: 270, y: 600 };
    let tapped = all.do_it(ScreenCommand::Tap(tap));
    assert!(matches!(tapped, ScreenDone::Tapped { label: None, .. }));
    assert!(!all.tree().on);
    all.power();
    all.sees(&["5 %", "Texts with Dad", "Kad būsi mājās?"]);
    all.power();
    assert!(!all.tree().on);
}

#[test]
fn a_call_to_somebody_with_everything_in_it() {
    let all = All::start();
    all.tap("Dialer");
    all.tap("Number");
    all.type_text("+999 00 000 001");
    all.tap("Call");
    all.sees(&["Anna", "Calling"]);
    all.secs(1);
    all.sees(&["Ringing there"]);
    all.secs(2);
    all.sees(&["Active", "00:00"]);
    all.tap("Keys");
    all.tap("5");
    all.tap("#");
    all.tap("Hold");
    all.secs(2);
    all.sees(&["On hold", "00:02"]);
    all.tap("Resume");

    all.call_from("mum");
    all.sees(&["Anna", "Active", "Mum", "Waiting"]);
    all.tap("Answer");
    all.sees(&["On hold", "Hang up Anna", "Hang up Mum"]);
    all.tap("Hang up Mum");
    all.sees(&["Anna", "Last call, Mum: Hung up here"]);
    all.tap("Hang up");
    all.sees(&["Call ended", "Anna", "00:02"]);
    all.tap("Close");

    all.tap("Call Jānis");
    all.secs(2);
    all.sees(&["Call ended", "Jānis", "Busy"]);
    let fault = Fault {
        on: FaultOn::Request(RequestKind::CallStart),
        kind: FaultKind::Fails,
        times: Some(1),
    };
    all.world(WorldCommand::Fault(fault));
    all.tap("Close");
    all.tap("Call Work");
    all.sees(&["Calling didn't work: it failed"]);
    all.tap("Dismiss");
    all.sees_not("Dismiss");
}

#[test]
fn texts_are_written_read_and_fail() {
    let all = All::start();
    all.text_from("dad", "Kad būsi mājās?");
    all.tap("Texts with Dad");
    all.tap("Message");
    all.type_text("On my way");
    all.do_it(ScreenCommand::Press(Key::Enter));
    all.sees(&["Kad būsi mājās?", "Received", "On my way", "Sent"]);
    all.secs(2);
    all.sees(&["Delivered"]);
    all.world(WorldCommand::Network(Coverage::None));
    all.type_text("Hello?");
    all.tap("Send");
    all.sees(&["No network", "Failed", "Send again"]);
    all.sees(&["Sending the text didn't work: no network"]);
    all.world(WorldCommand::Network(Coverage::Good));
    all.tap("Send again");
    all.sees(&["Sent"]);
    all.sees_not("Failed");
    all.tap("Back");
    all.sees_not("1 unread text");
}

#[test]
fn a_killed_phone_is_back_in_its_call() {
    let mut all = All::start();
    all.call_from("anna");
    all.tap("Answer");
    all.secs(5);
    all.kill("phone");
    all.until("No connection");
    all.secs(5);
    all.sees(&["No connection"]);
    all.run("phone");
    all.quiet();
    all.sees(&["Anna", "00:10"]);
    all.tap("Hang up");
    all.sees(&["Call ended", "00:10"]);
}

#[test]
fn a_killed_world_is_gone_and_comes_back() {
    let mut all = All::start();
    all.call_from("mum");
    all.tap("Answer");
    all.kill("world");
    all.until("Calls gone");
    all.quiet();
    all.sees(&["Call ended", "Mum", "Reason unknown"]);
    all.sees(&["Clock gone", "Battery gone", "Network gone", "Texts gone"]);
    all.tap("Close");
    let call = ScreenCommand::Tap(Target::Label("Call Mum".into()));
    let label = "Call Mum".into();
    assert_eq!(all.try_screen(call), Err(ScreenProblem::Disabled { label }));
    all.run("world");
    all.quiet();
    all.sees_not("Calls gone");
    all.tap("Call Anna");
    all.secs(4);
    all.sees(&["Anna", "00:01"]);
}

#[test]
fn a_killed_screen_forgets_only_where_it_was() {
    let mut all = All::start();
    all.call_from("anna");
    all.tap("Answer");
    all.kill("test-screen");
    all.secs(10);
    all.run("test-screen");
    all.quiet();
    all.sees(&["Anna", "00:10"]);
    // Two can't have the same socket.
    assert!(!all.spawn("test-screen").0.wait().unwrap().success());
    all.sees(&["Anna", "00:10"]);
}

#[test]
fn the_screen_starts_alone() {
    let mut all = All::nothing();
    all.run("test-screen");
    all.until("No connection");
    all.run("phone");
    all.until("Calls starting");
    all.run("world");
    all.quiet();
    all.sees(&["09:00", "Contacts"]);
}

#[test]
fn pictures_styles_and_taps_by_role() {
    let all = All::start();
    let ScreenDone::Tree(tree) = all.do_it(ScreenCommand::Tree { style: true }) else {
        panic!();
    };
    assert!(tree.theme.contains_key("accept"));
    assert!(tree.labelled("Dialer")[0].style.is_some());

    let path = all.instance.folder().join("now.png");
    let file = path.to_str().unwrap().to_string();
    let done = all.do_it(ScreenCommand::Screenshot { file: file.clone() });
    let (width, height) = (540, 1132);
    let shot = Screenshot {
        file,
        width,
        height,
    };
    assert_eq!(done, ScreenDone::Screenshot(shot));
    assert!(fs::read(&path).unwrap().starts_with(b"\x89PNG"));
    let file = "/there/is/no/such/folder.png".into();
    let wrong = all.try_screen(ScreenCommand::Screenshot { file });
    assert!(matches!(wrong, Err(ScreenProblem::Write { .. })));

    let tap = |role| {
        let label = "Dialer".into();
        all.try_screen(ScreenCommand::Tap(Target::WithRole { role, label }))
    };
    assert!(matches!(
        tap(Role::Slider),
        Err(ScreenProblem::NoRole { .. })
    ));
    tap(Role::Button).unwrap();
    assert!(matches!(
        tap(Role::Heading),
        Err(ScreenProblem::NotTappable { .. })
    ));
}

/// What a watcher is told, sent again, does the same.
#[test]
fn who_watches_is_told_what_was_done() {
    let all = All::start();
    let mut watcher = all.screen();
    let watching = watcher.ask::<ScreenProtocol>(ScreenCommand::Watch, LIMIT);
    assert_eq!(watching.unwrap(), Ok(ScreenDone::Watching));
    all.tap("Dialer");
    let (x, y) = all.tree().labelled("Number")[0].rect.middle();
    all.do_it(ScreenCommand::Tap(Target::At { x, y }));
    all.type_text("112");
    assert!(
        all.try_screen(ScreenCommand::Tap(Target::Label("?".into())))
            .is_err()
    );
    all.do_it(ScreenCommand::Press(Key::Backspace));
    let label = |label: &str| ScreenReport::Tapped(Target::Label(label.into()));
    let text = "112".into();
    let wanted = [
        label("Dialer"),
        label("Number"),
        ScreenReport::Typed { text },
        ScreenReport::Pressed(Key::Backspace),
    ];
    let again = All::start();
    for wanted in wanted {
        let told = watcher.report::<ScreenProtocol>(LIMIT).unwrap();
        assert_eq!(told, wanted);
        again.do_it(told.into());
    }
    assert_eq!(all.tree(), again.tree());
    assert_eq!(
        all.tree().labelled("Number")[0].value.as_deref(),
        Some("11")
    );
}
