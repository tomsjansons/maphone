//! Starts the program `world`, and talks to it as the phone and `sim` do.
use device_api::*;
use sim_api::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use wire::shell::{Caller, Event, Hub, Instance, Port, Quiet, What};
use wire::{LogLine, Message, MessageOf, Running, WhyBusy};

/// Only a failure takes this long.
const LIMIT: Duration = Duration::from_secs(10);

/// The program, in a folder of its own. Both are gone at the end.
struct Program {
    child: Child,
    instance: Instance,
}

impl Program {
    fn start(more: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("world-{}-{n}", std::process::id()));
        Self::start_in(folder, more)
    }

    fn start_in(folder: PathBuf, more: &[&str]) -> Self {
        let instance = Instance::open(folder).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_world"));
        let child = command
            .arg("--instance")
            .arg(instance.folder())
            .args(more)
            .spawn()
            .unwrap();
        Self { child, instance }
    }

    fn sim(&self) -> Caller {
        Caller::connect("sim", &self.instance.socket("world"), LIMIT).unwrap()
    }

    fn kill(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(self.instance.folder());
    }
}

type DeviceMessage = MessageOf<DeviceProtocol>;

struct Phone {
    hub: Hub<DeviceMessage>,
    port: Port<DeviceProtocol>,
    link: wire::shell::LinkId,
}

impl Phone {
    fn connect(program: &Program) -> Self {
        let mut hub = Hub::new("phone");
        let port = hub
            .connect("device", &program.instance.socket("device"), |message| {
                message
            })
            .unwrap();
        let opened: Event<DeviceMessage> = hub.next(Some(LIMIT)).unwrap();
        assert!(matches!(opened.what, What::Opened { .. }));
        let mut phone = Self {
            hub,
            port,
            link: opened.link,
        };
        // The connection is there, but only an answer shows that the world has noticed, and will report.
        phone.ask(Request::state_of(Device::Battery)).unwrap();
        phone
    }

    fn next(&mut self) -> What<DeviceMessage> {
        self.hub
            .next(Some(LIMIT))
            .expect("something from the world")
            .what
    }

    fn ask(&mut self, request: Request) -> Result<Answer, Error> {
        let asked = self.hub.request(self.port, self.link, request).unwrap();
        match self.next() {
            What::Message(Message::Answer { id, body }) if id == asked => body.result,
            other => panic!("{other:?}"),
        }
    }

    fn state(&mut self) -> CallState {
        match self.next() {
            What::Message(Message::Report {
                body:
                    Reported {
                        report: Report::Call(call),
                        ..
                    },
            }) => call.state,
            other => panic!("{other:?}"),
        }
    }
}

fn tell(sim: &mut Caller, command: WorldCommand) -> WorldDone {
    sim.ask::<WorldProtocol>(command, LIMIT).unwrap().unwrap()
}

fn call_from(who: &str) -> WorldCommand {
    WorldCommand::CallFrom {
        who: Who::from_word(who),
    }
}

#[test]
fn mum_calls_and_hangs_up() {
    let program = Program::start(&[]);
    let (mut phone, mut sim) = (Phone::connect(&program), program.sim());
    assert_eq!(
        phone.ask(Request::state_of(Device::Calls)),
        Ok(Answer::Calls(CallsState::default()))
    );

    let said = tell(&mut sim, call_from("mum"));
    assert_eq!(said.to_string(), "call 1 from Mum: ringing here");
    assert_eq!(phone.state(), CallState::RingingHere);
    tell(
        &mut sim,
        WorldCommand::TimeBy {
            by: Millis::secs(2),
        },
    );
    let call = CallId(1);
    phone
        .ask(Request::Calls(CallsRequest::Answer { call }))
        .unwrap();
    assert_eq!(
        phone.state(),
        CallState::Active {
            since: Millis::secs(2)
        }
    );
    tell(
        &mut sim,
        WorldCommand::OtherSide {
            who: None,
            does: OtherSide::HangsUp,
        },
    );
    assert_eq!(
        phone.state(),
        CallState::Ended {
            reason: EndReason::HungUpThere
        }
    );

    let log = std::fs::read_to_string(program.instance.log("world")).unwrap();
    let lines: Vec<LogLine> = log
        .lines()
        .map(|line| wire::decode(line.as_bytes()).unwrap())
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.event == "event" && line.at == Some(2000)),
        "{log}"
    );
}

#[test]
fn it_is_quiet_only_when_the_phone_has_handled_everything() {
    let mut program = Program::start(&[]);
    let mut phone = Phone::connect(&program);
    let own = program.instance.socket("phone");
    phone
        .hub
        .listen::<DeviceProtocol>(&own, |message| message)
        .unwrap();
    let phone_runs = (Running::new("phone", &["phone"]), own);
    let world_runs = (
        Running::new("world", &["device", "world"]),
        program.instance.socket("world"),
    );
    let mut quiet = Quiet::new("sim", [phone_runs.clone(), world_runs.clone()]);
    let mut sim = program.sim();
    // Somebody watches and never reads. That keeps nobody waiting.
    let mut watcher = program.sim();
    tell(&mut watcher, WorldCommand::Watch);
    // The phone in this test only reads when asked to, so here it doesn't answer.
    tell(&mut sim, WorldCommand::Charging { on: true });
    let busy = quiet.wait(Duration::from_millis(20)).unwrap_err();
    assert!(busy.iter().any(|busy| busy.program == "phone"), "{busy:?}");

    let (gone, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reports = 0;
        while let Some(event) = phone.hub.next(None) {
            let from_world = phone.port.is(&event);
            match event.what {
                What::Message(Message::Report { .. }) => reports += 1,
                What::Closed if from_world => _ = gone.send(reports),
                _ => {}
            }
        }
    });
    for level in 0..50 {
        tell(
            &mut sim,
            WorldCommand::Battery {
                level: Percent::new(level).unwrap(),
            },
        );
    }
    quiet.wait(LIMIT).unwrap();
    for level in 0..50 {
        let level = Percent::new(level).unwrap();
        let did = loop {
            match watcher.report::<WorldProtocol>(LIMIT).unwrap() {
                WorldReport::Did { command, .. }
                    if command != (WorldCommand::Charging { on: true }) =>
                {
                    break command;
                }
                _ => {}
            }
        };
        assert_eq!(did, WorldCommand::Battery { level });
    }

    // The world is killed on purpose: the phone alone can be quiet, without knowing who is gone.
    program.kill();
    assert_eq!(told.recv_timeout(LIMIT), Ok(51));
    Quiet::new("sim", [phone_runs.clone()]).wait(LIMIT).unwrap();
    // If it should be running, it isn't quiet.
    let busy = Quiet::new("sim", [phone_runs, world_runs]).wait(Duration::from_millis(500));
    assert!(
        busy.unwrap_err()
            .iter()
            .any(|busy| busy.why == WhyBusy::NotConnected("device".into()))
    );
}

#[test]
fn a_killed_phone_finds_its_call_and_a_killed_world_comes_back() {
    let mut program = Program::start(&[]);
    let mut sim = program.sim();
    let mut phone = Phone::connect(&program);
    tell(&mut sim, call_from("anna"));
    phone.state();
    phone
        .ask(Request::Calls(CallsRequest::Answer { call: CallId(1) }))
        .unwrap();
    drop(phone);

    let mut phone = Phone::connect(&program);
    let Ok(Answer::Calls(state)) = phone.ask(Request::state_of(Device::Calls)) else {
        panic!()
    };
    assert_eq!(state.calls[0].state, CallState::Active { since: Millis(0) });

    program.kill();
    assert_eq!(phone.next(), What::Closed);
    // The same folder, with the sockets that the killed one left behind.
    let _again = Program::start_in(program.instance.folder().into(), &[]);
    let What::Opened { .. } = phone.next() else {
        panic!("the phone connects again by itself")
    };
}

#[test]
fn what_cannot_be_read_is_answered() {
    use std::io::{BufRead, BufReader, Write};
    let program = Program::start(&[]);
    drop(program.sim());
    let mut raw =
        std::os::unix::net::UnixStream::connect(program.instance.socket("world")).unwrap();
    raw.set_read_timeout(Some(LIMIT)).unwrap();
    raw.write_all(b"hello?\n{\"request\":{\"id\":1,\"body\":{\"battery\":{\"level\":101}}}}\n")
        .unwrap();
    raw.write_all(b"{\"request\":{\"id\":2,\"body\":{\"battery\":{\"level\":3}}}}\n")
        .unwrap();
    let lines: Vec<String> = BufReader::new(raw)
        .lines()
        .take(3)
        .map(Result::unwrap)
        .collect();
    assert!(lines[0].starts_with("{\"error\":{\"id\":null"), "{lines:?}");
    assert!(
        lines[1].starts_with("{\"error\":{\"id\":1,") && lines[1].contains("at most 100"),
        "{lines:?}"
    );
    assert_eq!(
        lines[2],
        r#"{"answer":{"id":2,"body":{"Ok":{"battery":{"level":3,"charging":false}}}}}"#
    );
}

#[test]
fn the_real_clock_moves_by_itself() {
    let program = Program::start(&["--clock", "real", "--utc-offset", "120"]);
    let (mut phone, mut sim) = (Phone::connect(&program), program.sim());
    let Ok(Answer::Time(state)) = phone.ask(Request::state_of(Device::Time)) else {
        panic!()
    };
    assert_eq!(state.clock.offset_minutes(), 120);
    // Comes by itself, without any command. It is due after a few real milliseconds.
    let WorldDone::Situation(now) = tell(&mut sim, WorldCommand::Situation) else {
        panic!()
    };
    let wake = now.at.plus(Millis(30));
    phone.ask(Request::WakeAt { at: Some(wake) }).unwrap();
    let What::Message(Message::Report { body }) = phone.next() else {
        panic!()
    };
    assert!(body.report == Report::WakeUp && body.at >= wake, "{body:?}");
}

#[test]
fn two_worlds_do_not_share_a_folder() {
    let program = Program::start(&[]);
    drop(program.sim());
    let mut second = Command::new(env!("CARGO_BIN_EXE_world"));
    second
        .arg("--instance")
        .arg(program.instance.folder())
        .stderr(Stdio::piped());
    let second = second.output().unwrap();
    assert!(!second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("device.sock"));
}

#[test]
fn it_prints_contacts_and_explains_itself() {
    let program = || Command::new(env!("CARGO_BIN_EXE_world"));
    let contacts = program().arg("--contacts").output().unwrap();
    let contacts: Vec<phone_api::Contact> = serde_json::from_slice(&contacts.stdout).unwrap();
    assert_eq!(contacts.len(), 6);
    for wrong in [
        vec![],
        vec!["--clock", "sundial"],
        vec!["--what"],
        vec!["--instance"],
    ] {
        assert_eq!(
            program()
                .args(&wrong)
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .code(),
            Some(2),
            "{wrong:?}"
        );
    }
}
