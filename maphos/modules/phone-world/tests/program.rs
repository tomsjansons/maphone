//! The real programs `world` and `phone`, over sockets. Each test has its own folder, and they run at the same time.
//!
//! The time is made up, and nothing here sleeps: a step waits until all is quiet, or until something is shown, with a limit that only a
//! failure reaches.
use device_api::*;
use phone_api::*;
use sim_api::{
    Coverage, Fault, FaultKind, FaultOn, OtherSide, Who as From, WorldCommand, WorldDone,
    WorldProblem, WorldProtocol,
};
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use wire::shell::{Caller, Instance, Quiet};
use wire::{LogLine, Running};

const LIMIT: Duration = Duration::from_secs(10);
const ANNA: &str = "+99900000001";
const MUM: &str = "+99900000002";
const DAD: &str = "+99900000003";
const JANIS: &str = "+99900000004";
const WORK: &str = "+99900000005";

struct Program(Child);

impl Program {
    fn start(path: &str, instance: &Instance) -> Self {
        let mut command = Command::new(path);
        let child = command.arg("--instance").arg(instance.folder());
        Self(child.spawn().unwrap())
    }
}

/// As with `kill -9`: it can't tidy up.
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct All {
    instance: Instance,
    world: Option<Program>,
    phone: Option<Program>,
}

impl Drop for All {
    fn drop(&mut self) {
        self.world = None;
        self.phone = None;
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(self.instance.folder());
        }
    }
}

fn number(n: &str) -> PhoneNumber {
    PhoneNumber::new(n).unwrap()
}

impl All {
    fn nothing() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder: PathBuf =
            std::env::temp_dir().join(format!("phone-world-{}-{n}", std::process::id()));
        let instance = Instance::open(folder).unwrap();
        // As `world --contacts` prints them.
        let people = serde_json::to_vec_pretty(&world::people()).unwrap();
        fs::write(instance.data().join("contacts.json"), people).unwrap();
        Self {
            instance,
            world: None,
            phone: None,
        }
    }

    fn start() -> Self {
        let mut all = Self::nothing();
        all.start_world();
        all.start_phone();
        all.quiet();
        all
    }

    fn start_world(&mut self) {
        let program = env!("CARGO_BIN_EXE_test-world");
        self.world = Some(Program::start(program, &self.instance));
    }

    fn start_phone(&mut self) {
        let program = env!("CARGO_BIN_EXE_test-phone");
        self.phone = Some(Program::start(program, &self.instance));
    }

    fn quiet(&self) {
        let mut programs = vec![];
        if self.world.is_some() {
            let world = Running::new("world", &["device", "world"]);
            programs.push((world, self.instance.socket("world")));
        }
        if self.phone.is_some() {
            let phone = Running::new("phone", &["phone"]);
            programs.push((phone, self.instance.socket("phone")));
        }
        if let Err(busy) = Quiet::new("test", programs).wait(LIMIT) {
            panic!("{busy:?}");
        }
    }

    fn try_tell(&self, command: WorldCommand) -> Result<WorldDone, WorldProblem> {
        let mut sim = Caller::connect("test", &self.instance.socket("world"), LIMIT).unwrap();
        let done = sim.ask::<WorldProtocol>(command, LIMIT).unwrap();
        self.quiet();
        done
    }

    fn tell(&self, command: WorldCommand) -> WorldDone {
        self.try_tell(command).unwrap()
    }

    fn call_from(&self, who: &str) {
        let who = From::from_word(who);
        self.tell(WorldCommand::CallFrom { who });
    }

    fn text_from(&self, who: &str, body: &str) {
        self.tell(WorldCommand::TextFrom {
            who: From::from_word(who),
            body: body.into(),
        });
    }

    fn other_side(&self, who: &str, does: OtherSide) {
        let who = Some(From::from_word(who));
        self.tell(WorldCommand::OtherSide { who, does });
    }

    fn device(&self, device: Device, here: bool) {
        self.tell(WorldCommand::Device { device, here });
    }

    fn fault(&self, on: RequestKind, kind: FaultKind, times: Option<u32>) {
        self.tell(WorldCommand::Fault(Fault {
            on: FaultOn::Request(on),
            kind,
            times,
        }));
    }

    fn battery(&self, level: u8) {
        let level = Percent::new(level).unwrap();
        self.tell(WorldCommand::Battery { level });
    }

    /// Time passes, as `sim time` does it.
    fn time(&self, by: Millis) {
        let mut done = self.tell(WorldCommand::TimeBy { by });
        loop {
            match done {
                WorldDone::Time { at, target, .. } if at == target => return,
                WorldDone::Time { target, .. } => {
                    done = self.tell(WorldCommand::TimeTo { at: target });
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn secs(&self, secs: u64) {
        self.time(Millis::secs(secs));
    }

    fn screen(&self) -> Caller {
        Caller::connect("screen", &self.instance.socket("phone"), LIMIT).unwrap()
    }

    /// What a screen that starts now is shown.
    fn seen(&self) -> Snapshot {
        self.screen().report::<PhoneProtocol>(LIMIT).unwrap()
    }

    /// For what comes by itself a moment later, such as noticing that a program was killed.
    fn until(&self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut screen = self.screen();
        loop {
            let seen = screen.report::<PhoneProtocol>(LIMIT).unwrap();
            if wanted(&seen) {
                return seen;
            }
        }
    }

    fn ask(&self, ask: Ask) -> Result<(), Refused> {
        let answer = self.screen().ask::<PhoneProtocol>(ask, LIMIT).unwrap();
        self.quiet();
        answer
    }

    fn dial(&self, to: &str) {
        self.ask(Ask::Dial { number: number(to) }).unwrap();
    }

    fn answer(&self) {
        let call = self.id(ShownState::RingingHere);
        self.ask(Ask::Answer { call }).unwrap();
    }

    fn id(&self, state: ShownState) -> CallId {
        let calls = self.seen().calls;
        let call = calls.iter().find(|call| call.state == state);
        call.unwrap_or_else(|| panic!("none is {state:?}: {calls:?}"))
            .id
    }

    /// The calls as `name: state`.
    fn calls(&self) -> Vec<String> {
        let calls = self.seen().calls;
        calls
            .iter()
            .map(|c| format!("{}: {:?}", c.who, c.state))
            .collect()
    }

    /// The last call that ended, as `name`, reason, seconds.
    fn ended(&self) -> (String, Option<EndReason>, Option<u64>) {
        let ended = self.seen().last_ended.expect("a call has ended");
        assert_eq!(self.seen().calls, []);
        (ended.who.to_string(), ended.reason, ended.seconds)
    }

    fn ended_by(&self, who: &str, reason: EndReason, seconds: Option<u64>) {
        assert_eq!(self.ended(), (who.to_string(), Some(reason), seconds));
    }

    fn problems(&self) -> Vec<(Action, Why)> {
        let problems = self.seen().problems;
        problems.iter().map(|p| (p.action, p.why)).collect()
    }

    /// The texts with this number, as body and state.
    fn texts(&self, with: &str) -> Vec<(String, MessageState)> {
        let with = Sender::Number(number(with));
        let threads = self.seen().threads;
        let thread = threads.into_iter().find(|thread| thread.with == with);
        let messages = thread.map(|thread| thread.messages).unwrap_or_default();
        messages.into_iter().map(|m| (m.body, m.state)).collect()
    }

    fn send(&self, to: &str, body: &str) {
        let (to, body) = (number(to), body.into());
        self.ask(Ask::SendText { to, body }).unwrap();
    }
}

#[test]
fn out_answered_held_and_hung_up_here() {
    let all = All::start();
    all.dial(ANNA);
    assert_eq!(all.calls(), ["Anna: Starting"]);
    all.secs(1);
    assert_eq!(all.calls(), ["Anna: RingingThere"]);
    all.secs(2);
    assert_eq!(all.calls(), ["Anna: Active { seconds: 0 }"]);
    all.time(Millis(7_999));
    assert_eq!(all.calls(), ["Anna: Active { seconds: 7 }"]);
    all.time(Millis(1));
    let call = all.id(ShownState::Active { seconds: 8 });
    let tone = Tone::new('5').unwrap();
    all.ask(Ask::Tone { call, tone }).unwrap();
    all.ask(Ask::Hold { call }).unwrap();
    all.secs(2);
    assert_eq!(all.calls(), ["Anna: OnHold { seconds: 10 }"]);
    assert_eq!(all.ask(Ask::Tone { call, tone }), Err(Refused::NotNow));
    assert_eq!(all.ask(Ask::Hold { call }), Err(Refused::NotNow));
    all.ask(Ask::Resume { call }).unwrap();
    assert_eq!(all.calls(), ["Anna: Active { seconds: 10 }"]);
    all.ask(Ask::HangUp { call }).unwrap();
    all.ended_by("Anna", EndReason::HungUpHere, Some(10));
    assert_eq!(all.ask(Ask::HangUp { call }), Err(Refused::Unknown));
    all.ask(Ask::DismissEnded { call }).unwrap();
    assert_eq!(all.seen().last_ended, None);
    assert_eq!(all.problems(), []);
}

#[test]
fn out_and_every_other_end() {
    let all = All::start();
    all.dial(MUM);
    all.secs(38);
    all.ended_by("Mum", EndReason::HungUpThere, Some(30));
    all.dial(JANIS);
    assert_eq!(all.seen().last_ended, None);
    all.secs(2);
    all.ended_by("Jānis", EndReason::Busy, None);
    all.dial("12345");
    all.ended_by("12345", EndReason::Failed, None);
    all.dial(WORK);
    all.secs(60);
    all.ended_by("Work", EndReason::NoAnswer, None);

    all.dial(ANNA);
    let call = all.id(ShownState::Starting);
    all.ask(Ask::HangUp { call }).unwrap();
    all.ended_by("Anna", EndReason::HungUpHere, None);
    all.dial(ANNA);
    all.secs(1);
    let call = all.id(ShownState::RingingThere);
    all.ask(Ask::HangUp { call }).unwrap();
    all.ended_by("Anna", EndReason::HungUpHere, None);

    all.dial(ANNA);
    all.secs(5);
    all.other_side(ANNA, OtherSide::LosesLine);
    all.ended_by("Anna", EndReason::LineLost, Some(2));
    all.tell(WorldCommand::Network(Coverage::None));
    assert_eq!(all.seen().network, Some(Network::None));
    all.dial(ANNA);
    all.ended_by("Anna", EndReason::NoNetwork, None);
}

#[test]
fn dad_refuses_and_sends_a_text() {
    let all = All::start();
    all.dial(DAD);
    all.secs(4);
    all.ended_by("Dad", EndReason::Refused, None);
    all.secs(2);
    let thread = &all.seen().threads[0];
    assert_eq!((thread.name.as_deref(), thread.unread), (Some("Dad"), 1));
    let with = thread.with.clone();
    all.ask(Ask::MarkRead { with }).unwrap();
    assert_eq!(all.seen().threads[0].unread, 0);
}

#[test]
fn in_and_every_end() {
    let all = All::start();
    all.call_from("mum");
    assert_eq!(all.calls(), ["Mum: RingingHere"]);
    all.answer();
    all.secs(3);
    assert_eq!(all.calls(), ["Mum: Active { seconds: 3 }"]);
    all.other_side("mum", OtherSide::HangsUp);
    all.ended_by("Mum", EndReason::HungUpThere, Some(3));
    assert!(!all.seen().last_ended.unwrap().is_missed());

    // Nobody answers.
    all.call_from("hidden");
    assert_eq!(all.calls(), ["Hidden number: RingingHere"]);
    all.secs(45);
    all.ended_by("Hidden number", EndReason::HungUpThere, None);
    assert!(all.seen().last_ended.unwrap().is_missed());

    all.call_from("anna");
    let call = all.id(ShownState::RingingHere);
    all.ask(Ask::HangUp { call }).unwrap();
    all.ended_by("Anna", EndReason::HungUpHere, None);
    assert!(!all.seen().last_ended.unwrap().is_missed());

    all.call_from("anna");
    all.tell(WorldCommand::Network(Coverage::None));
    all.ended_by("Anna", EndReason::LineLost, None);
}

#[test]
fn a_second_call_waits_and_they_change_places() {
    let all = All::start();
    all.dial(ANNA);
    all.secs(5);
    all.call_from("mum");
    assert_eq!(
        all.calls(),
        ["Anna: Active { seconds: 2 }", "Mum: RingingHere"]
    );
    // A real modem would answer Mum instead.
    let anna = all.id(ShownState::Active { seconds: 2 });
    assert_eq!(all.ask(Ask::Hold { call: anna }), Err(Refused::NotNow));
    all.answer();
    all.secs(1);
    assert_eq!(
        all.calls(),
        ["Anna: OnHold { seconds: 3 }", "Mum: Active { seconds: 1 }"]
    );
    let third = Ask::Dial {
        number: number(WORK),
    };
    assert_eq!(all.ask(third), Err(Refused::NotNow));
    all.ask(Ask::Resume { call: anna }).unwrap();
    assert_eq!(
        all.calls(),
        ["Anna: Active { seconds: 3 }", "Mum: OnHold { seconds: 1 }"]
    );
    all.ask(Ask::HangUp { call: anna }).unwrap();
    assert_eq!(all.calls(), ["Mum: OnHold { seconds: 1 }"]);
    assert_eq!(all.seen().last_ended.unwrap().who.to_string(), "Anna");
    let mum = all.id(ShownState::OnHold { seconds: 1 });
    all.ask(Ask::HangUp { call: mum }).unwrap();
    all.ended_by("Mum", EndReason::HungUpHere, Some(1));
}

#[test]
fn a_call_comes_in_while_another_is_started() {
    let all = All::start();
    // The phone has sent its request, and the world will see it only after Mum's call: both are asked at once.
    let mut screen = all.screen();
    let mut sim = Caller::connect("test", &all.instance.socket("world"), LIMIT).unwrap();
    let call = WorldCommand::CallFrom {
        who: From::from_word("mum"),
    };
    std::thread::scope(|both| {
        both.spawn(|| sim.ask::<WorldProtocol>(call, LIMIT).unwrap().unwrap());
        both.spawn(|| {
            let dial = Ask::Dial {
                number: number(ANNA),
            };
            // `NotNow` if it knows of Mum already.
            let _ = screen.ask::<PhoneProtocol>(dial, LIMIT).unwrap();
        });
    });
    all.quiet();
    // Who came first differs. But it always fits together, and both can be ended.
    let calls = all.seen().calls;
    assert!(calls.iter().any(|c| c.state == ShownState::RingingHere));
    if calls.len() == 1 {
        assert!(matches!(
            all.problems()[..],
            [] | [(Action::Dial, Why::Device(Error::NotNow))]
        ));
    }
    let call = all.id(ShownState::RingingHere);
    let can = if calls.len() == 1 {
        Ok(())
    } else {
        Err(Refused::NotNow)
    };
    assert_eq!(all.ask(Ask::Answer { call }), can);
    for call in calls {
        all.ask(Ask::HangUp { call: call.id }).unwrap();
    }
    assert_eq!(all.calls(), [""; 0]);
}

#[test]
fn the_network_is_lost_during_an_answered_call() {
    let all = All::start();
    all.dial(ANNA);
    all.secs(8);
    all.call_from("mum");
    all.answer();
    all.secs(2);
    assert_eq!(
        all.calls(),
        ["Anna: OnHold { seconds: 7 }", "Mum: Active { seconds: 2 }"]
    );
    all.tell(WorldCommand::Network(Coverage::None));
    let seen = all.seen();
    assert_eq!((seen.calls, seen.network), (vec![], Some(Network::None)));
    assert_eq!(seen.last_ended.unwrap().reason, Some(EndReason::LineLost));

    // And with a single one, also its length.
    all.tell(WorldCommand::Network(Coverage::Good));
    all.call_from("mum");
    all.answer();
    all.secs(4);
    all.tell(WorldCommand::Network(Coverage::None));
    all.ended_by("Mum", EndReason::LineLost, Some(4));
    assert_eq!(all.problems(), []);
    all.tell(WorldCommand::Network(Coverage::Good));
    all.dial(ANNA);
    all.secs(4);
    assert_eq!(all.calls(), ["Anna: Active { seconds: 1 }"]);
}

#[test]
fn a_killed_phone_finds_its_call_again() {
    let mut all = All::start();
    all.dial(ANNA);
    all.secs(10);
    all.phone = None;
    all.secs(20);
    all.start_phone();
    all.quiet();
    assert_eq!(all.calls(), ["Anna: Active { seconds: 27 }"]);
    all.secs(1);
    let call = all.id(ShownState::Active { seconds: 28 });
    all.ask(Ask::HangUp { call }).unwrap();
    all.ended_by("Anna", EndReason::HungUpHere, Some(28));
}

#[test]
fn a_killed_world_is_gone_and_comes_back() {
    let mut all = All::start();
    all.call_from("mum");
    all.answer();
    all.secs(4);
    all.world = None;
    let seen = all.until(|seen| seen.devices == Devices::all(Presence::Gone));
    assert_eq!((seen.battery, seen.network, seen.clock), (None, None, None));
    assert_eq!(all.ended(), ("Mum".into(), None, Some(4)));
    let dial = Ask::Dial {
        number: number(ANNA),
    };
    let no = Err(Refused::NoDevice(Device::Calls));
    assert_eq!(all.ask(dial), no);

    all.start_world();
    all.quiet();
    assert_eq!(all.seen().devices, Devices::all(Presence::Here));
    all.dial(ANNA);
    all.secs(4);
    assert_eq!(all.calls(), ["Anna: Active { seconds: 1 }"]);
}

#[test]
fn a_phone_starts_alone_and_without_a_modem() {
    let mut all = All::nothing();
    all.start_phone();
    all.quiet();
    assert_eq!(all.seen().devices, Devices::all(Presence::Asking));
    all.start_world();
    all.quiet();
    all.phone = None;
    for device in Device::ALL {
        all.device(device, false);
    }
    all.start_phone();
    all.quiet();
    let seen = all.seen();
    assert_eq!(seen.devices, Devices::all(Presence::Missing));
    assert_eq!(seen.power, Power::On);
    let dial = Ask::Dial {
        number: number(ANNA),
    };
    let no = Err(Refused::NoDevice(Device::Calls));
    assert_eq!(all.ask(dial.clone()), no);
    all.device(Device::Calls, true);
    all.ask(dial).unwrap();
    all.secs(5);
    assert_eq!(all.calls(), ["Anna: Active { seconds: 2 }"]);
    all.device(Device::Calls, false);
    all.ended_by("Anna", EndReason::LineLost, Some(2));
    assert_eq!(all.seen().devices.calls, Presence::Gone);
}

/// The scenario from the roadmap, without the screen.
#[test]
fn mum_dad_and_the_battery() {
    let all = All::start();
    all.battery(3);
    assert_eq!(all.seen().battery.unwrap().level.get(), 3);
    all.call_from("mum");
    all.text_from("dad", "Kad būsi mājās?");
    assert_eq!(all.calls(), ["Mum: RingingHere"]);
    let text = |body: &str| (body.to_string(), MessageState::Received);
    assert_eq!(all.texts(DAD), [text("Kad būsi mājās?")]);
    all.answer();
    all.secs(10);
    assert_eq!(all.calls(), ["Mum: Active { seconds: 10 }"]);
    all.battery(0);
    assert_eq!(all.seen().power, Power::Off);
    let WorldDone::Situation(world) = all.tell(WorldCommand::Situation) else {
        panic!();
    };
    assert_eq!(world.calls, []);

    // While it is off, nobody gets through, and a text waits.
    all.call_from("anna");
    all.text_from("dad", "?");
    assert_eq!(all.ask(Ask::TurnOn), Err(Refused::Off));
    all.battery(5);
    assert_eq!(all.seen().power, Power::Off);
    all.ask(Ask::TurnOn).unwrap();
    let seen = all.seen();
    assert_eq!((seen.power, seen.calls.len()), (Power::On, 0));
    assert_eq!(all.texts(DAD), [text("Kad būsi mājās?"), text("?")]);
}

#[test]
fn requests_that_fail_get_lost_or_lose_their_answer() {
    let all = All::start();
    all.fault(RequestKind::CallStart, FaultKind::Fails, Some(1));
    all.dial(ANNA);
    let failed = Why::Device(Error::Failed);
    assert_eq!(all.problems(), [(Action::Dial, failed)]);
    all.fault(RequestKind::CallStart, FaultKind::Ignored, Some(1));
    all.dial(ANNA);
    all.secs(5);
    let dial = [(Action::Dial, failed), (Action::Dial, Why::NoAnswer)];
    assert_eq!(all.problems(), dial);
    all.fault(RequestKind::CallStart, FaultKind::AnswerLost, Some(1));
    all.dial(ANNA);
    all.secs(5);
    assert_eq!(all.calls(), ["Anna: Active { seconds: 2 }"]);
    assert_eq!(all.problems(), dial);

    // The phone goes on trying to hang up, and succeeds as soon as the fault is over.
    let call = all.id(ShownState::Active { seconds: 2 });
    all.fault(RequestKind::CallHangUp, FaultKind::Ignored, Some(2));
    all.ask(Ask::HangUp { call }).unwrap();
    all.secs(9);
    assert_eq!(all.calls().len(), 1);
    all.secs(1);
    all.ended_by("Anna", EndReason::HungUpHere, Some(12));

    // A device that says nothing at all is as good as gone. Also for the user's eyes.
    all.dial(ANNA);
    all.secs(5);
    let call = all.id(ShownState::Active { seconds: 2 });
    all.tell(WorldCommand::Fault(Fault {
        on: FaultOn::Device(Device::Calls),
        kind: FaultKind::Ignored,
        times: None,
    }));
    all.ask(Ask::HangUp { call }).unwrap();
    all.secs(15);
    assert_eq!(all.ended(), ("Anna".into(), None, Some(17)));
    assert_eq!(all.seen().devices.calls, Presence::Gone);
    all.tell(WorldCommand::NoFaults);
    all.secs(5);
    assert_eq!(all.seen().devices.calls, Presence::Here);
    all.ended_by("Anna", EndReason::HungUpHere, Some(22));
}

#[test]
fn the_phone_gets_over_a_lost_alarm() {
    let all = All::start();
    all.fault(RequestKind::WakeAt, FaultKind::Ignored, None);
    all.call_from("mum");
    all.answer();
    // The phone hears nothing of this, and only the laptop's clock can help: after a second it sets its alarm again. This is the one
    // test that needs a real second. Somebody asks the phone something all the time, and that must not put it off.
    all.tell(WorldCommand::NoFaults);
    all.tell(WorldCommand::TimeBy { by: Millis(3_500) });
    let start = Instant::now();
    let mut screen = all.screen();
    while all.seen().calls[0].state == (ShownState::Active { seconds: 0 }) {
        assert!(start.elapsed() < LIMIT, "it never sets its alarm again");
        let call = CallId(99);
        let no = screen.ask::<PhoneProtocol>(Ask::DismissEnded { call }, LIMIT);
        assert_eq!(no.unwrap(), Err(Refused::Unknown));
    }
}

#[test]
fn texts_are_sent_delivered_and_fail() {
    let mut all = All::start();
    all.send(ANNA, "Labrīt");
    let is = |state| [("Labrīt".to_string(), state)];
    assert_eq!(all.texts(ANNA), is(MessageState::Sent));
    all.secs(2);
    assert_eq!(all.texts(ANNA), is(MessageState::Delivered));
    all.send("12345", "a");
    all.secs(2);
    assert_eq!(all.texts("12345"), [("a".into(), MessageState::Failed)]);

    all.tell(WorldCommand::Network(Coverage::None));
    all.send(MUM, "b");
    let failed = (Action::SendText, Why::Device(Error::NoNetwork));
    assert_eq!(all.problems(), [failed]);
    assert_eq!(all.texts(MUM), [("b".into(), MessageState::Failed)]);
    all.tell(WorldCommand::Network(Coverage::Good));
    let message = all.seen().threads[0].messages[0].id;
    all.ask(Ask::SendAgain { message }).unwrap();
    assert_eq!(all.texts(MUM), [("b".into(), MessageState::Sent)]);
    assert_eq!(all.ask(Ask::SendAgain { message }), Err(Refused::NotNow));

    // It arrives while the phone isn't running.
    all.phone = None;
    all.secs(2);
    all.start_phone();
    all.quiet();
    assert_eq!(all.texts(MUM), [("b".into(), MessageState::Delivered)]);

    // No answer: it may have been sent.
    all.fault(RequestKind::TextSend, FaultKind::AnswerLost, None);
    all.send(MUM, "c");
    all.secs(29);
    assert_eq!(all.texts(MUM)[1].1, MessageState::Sending);
    all.secs(1);
    assert_eq!(all.texts(MUM)[1].1, MessageState::Unknown);
}

#[test]
fn no_text_is_lost_or_doubled_by_a_restart() {
    let mut all = All::start();
    // The device isn't told that it may forget it, so it tells it again to the next phone.
    all.fault(RequestKind::TextTaken, FaultKind::Ignored, None);
    all.text_from("dad", "1");
    all.phone = None;
    all.text_from("dad", "2");
    all.tell(WorldCommand::NoFaults);
    all.start_phone();
    all.quiet();
    let came = |body: &str| (body.to_string(), MessageState::Received);
    assert_eq!(all.texts(DAD), [came("1"), came("2")]);

    // The world starts anew and gives the same numbers again, but these are other texts.
    all.world = None;
    all.start_world();
    all.until(|seen| seen.devices.texts == Presence::Here);
    all.quiet();
    all.text_from("dad", "3");
    assert_eq!(all.texts(DAD), [came("1"), came("2"), came("3")]);
}

#[test]
fn killed_at_any_moment_nothing_confirmed_is_lost() {
    let mut all = All::start();
    let mut confirmed = vec![];
    for round in 0..8 {
        // Many at once, and killed after so many answers, in the middle of the rest.
        let mut asker = all.screen();
        let socket = all.instance.socket("phone");
        let more = std::thread::spawn(move || {
            let Ok(mut other) = Caller::connect("other", &socket, LIMIT) else {
                return;
            };
            for n in 0.. {
                let (to, body) = (number(ANNA), format!("other {round} {n}"));
                let ask = Ask::SendText { to, body };
                if other.ask::<PhoneProtocol>(ask, LIMIT).is_err() {
                    return;
                }
            }
        });
        for n in 0..=round {
            let body = format!("{round} {n}");
            let to = number(MUM);
            let ask = Ask::SendText {
                to,
                body: body.clone(),
            };
            asker.ask::<PhoneProtocol>(ask, LIMIT).unwrap().unwrap();
            confirmed.push(body);
        }
        all.phone = None;
        more.join().unwrap();
        all.start_phone();
        all.quiet();
        let there: Vec<String> = all.texts(MUM).into_iter().map(|(body, _)| body).collect();
        let shown = &confirmed[confirmed.len().saturating_sub(there.len())..];
        assert!(there.len() > usize::from(round > 0));
        assert_eq!(there, shown);
        for file in fs::read_dir(all.instance.data().join("texts")).unwrap() {
            let path = file.unwrap().path();
            assert_eq!(path.extension().unwrap(), "json", "{path:?}");
            let text: phone::Text = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert!(!text.body.is_empty());
        }
    }
    let log = fs::read_to_string(all.instance.log("phone")).unwrap();
    assert!(!log.contains("unreadable_data"), "a file was broken");
}

#[test]
fn a_new_phone_after_its_data_is_deleted_and_broken_files_do_no_harm() {
    let mut all = All::start();
    all.text_from("dad", "1");
    all.phone = None;
    let texts = all.instance.data().join("texts");
    fs::write(texts.join("7.json"), "{ half").unwrap();
    fs::write(texts.join("8.new"), "{ half").unwrap();
    fs::write(all.instance.data().join("contacts.json"), "?").unwrap();
    all.start_phone();
    all.quiet();
    assert_eq!(all.texts(DAD).len(), 1);
    assert_eq!(all.seen().contacts, []);
    // The broken one stays for whoever wants to repair it, and no new one takes its name.
    all.text_from("dad", "2");
    let newest = all.seen().threads[0].messages[1].id;
    assert_eq!(newest, MessageId(9));
    assert!(texts.join("7.json").exists() && !texts.join("8.new").exists());

    all.phone = None;
    fs::remove_dir_all(all.instance.data()).unwrap();
    all.start_phone();
    all.quiet();
    assert_eq!((all.seen().threads, all.seen().contacts), (vec![], vec![]));
    let log = fs::read_to_string(all.instance.log("phone")).unwrap();
    for line in log.lines() {
        let _: LogLine = serde_json::from_str(line).unwrap();
    }
}

#[test]
fn strange_files_stop_nothing_and_stay() {
    let mut all = All::start();
    all.text_from("dad", "1");
    all.phone = None;
    let texts = all.instance.data().join("texts");
    let good = fs::read_to_string(texts.join("1.json")).unwrap();
    let text = |id: u64, body: &str, change: fn(&mut phone::Text)| {
        let mut text: phone::Text = serde_json::from_str(&good).unwrap();
        (text.id, text.body) = (MessageId(id), body.into());
        change(&mut text);
        serde_json::to_string(&text).unwrap()
    };
    let bank = |text: &mut phone::Text| {
        text.with = Sender::Name("Bank".into());
        text.state = MessageState::Failed;
    };
    let max = u64::MAX;
    let files = [
        ("2.json".into(), text(2, &"\u{1}".repeat(200_000), |_| {})),
        (format!("{max}.json"), text(max, "high", |_| {})),
        (format!("{max}.new"), "{ half".into()),
        ("3.json".into(), text(3, "to a name", bank)),
        ("04.json".into(), text(4, "another name for 4", |_| {})),
        ("5.txt".into(), text(5, "no text", |_| {})),
    ];
    for (name, content) in &files {
        fs::write(texts.join(name), content).unwrap();
    }
    fs::create_dir(texts.join("8.new")).unwrap();
    fs::create_dir(texts.join("7.json")).unwrap();
    all.start_phone();
    all.quiet();
    let came = |body: &str| (body.to_string(), MessageState::Received);
    assert_eq!(all.texts(DAD), [came("1")]);
    assert_eq!(all.seen().threads.len(), 1);

    all.text_from("dad", "2");
    all.text_from("dad", "3");
    all.phone = None;
    all.start_phone();
    all.quiet();
    assert_eq!(all.texts(DAD), [came("1"), came("2"), came("3")]);
    assert_eq!(all.seen().threads[0].messages[1].id, MessageId(9));
    for (name, content) in &files {
        assert_eq!(fs::read_to_string(texts.join(name)).unwrap(), *content);
    }
    assert!(texts.join("8.new").is_dir() && texts.join("7.json").is_dir());
    let log = fs::read_to_string(all.instance.log("phone")).unwrap();
    let noted = log.matches("unreadable_data").count();
    assert_eq!(noted, 2 * (files.len() + 2), "twice, as it started twice");
}

#[test]
fn a_text_that_cannot_be_stored_is_refused() {
    let all = All::start();
    // The name it would be written under is taken by a folder.
    let texts = all.instance.data().join("texts");
    fs::create_dir(texts.join("1.new")).unwrap();
    let send = || Ask::SendText {
        to: number(ANNA),
        body: "a".into(),
    };
    assert_eq!(all.ask(send()), Err(Refused::NotStored));
    assert_eq!(all.seen().threads, []);
    assert!(!texts.join("1.json").exists());
    all.ask(send()).unwrap();
    assert_eq!(all.texts(ANNA), [("a".into(), MessageState::Sent)]);
}

#[test]
fn only_one_phone_runs_in_a_folder() {
    let all = All::start();
    let mut second = Program::start(env!("CARGO_BIN_EXE_test-phone"), &all.instance);
    assert!(!second.0.wait().unwrap().success());
    all.call_from("mum");
    assert_eq!(all.calls(), ["Mum: RingingHere"]);
}
