//! The core alone, with a device layer that says what the test wants. What a device layer that works does to it is tested in
//! `phone-world`.
use device_api::*;
use phone::{Effect, Event, Kept, Phone, Text};
use phone_api::*;

const SCREEN: u64 = 1;

struct Rig {
    phone: Phone,
    at: Millis,
    /// Everything that came out and wasn't looked at yet.
    out: Vec<Effect>,
    asks: u64,
    disk_works: bool,
    disk: Vec<Text>,
}

fn number(n: &str) -> PhoneNumber {
    PhoneNumber::new(n).unwrap()
}

fn call(id: u64, state: CallState) -> Call {
    Call {
        id: CallId(id),
        direction: Direction::In,
        number: Some(number("1")),
        state,
    }
}

const ACTIVE: CallState = CallState::Active { since: Millis(0) };

fn text_in(id: u64, body: &str) -> IncomingText {
    IncomingText {
        id: TextId(id),
        from: Sender::Number(number("1")),
        body: body.into(),
        sent: WallTime::new(1_800_000_000_000, 120).unwrap(),
    }
}

impl Rig {
    /// Connected, and nobody has answered yet.
    fn silent(kept: Kept) -> Self {
        let mut rig = Self {
            phone: Phone::new(kept),
            at: Millis(0),
            out: vec![],
            asks: 0,
            disk_works: true,
            disk: vec![],
        };
        rig.step(Event::ScreenCame { screen: SCREEN });
        rig.step(Event::DevicesCame);
        rig
    }

    /// Everything works, and there is nothing going on.
    fn new() -> Self {
        let mut rig = Self::silent(Kept::default());
        rig.answer_states(vec![], vec![]);
        rig
    }

    fn answer_states(&mut self, calls: Vec<Call>, waiting: Vec<IncomingText>) {
        for device in Device::ALL {
            if let Some(id) = self.find(&Request::state_of(device)) {
                let answer = match device {
                    Device::Calls => Answer::Calls(CallsState {
                        calls: calls.clone(),
                    }),
                    Device::Texts => Answer::Texts(TextsState {
                        started: 7,
                        waiting: waiting.clone(),
                        sent: vec![],
                    }),
                    Device::Battery => Answer::Battery(battery(50)),
                    Device::Network => Answer::Network(Network::None),
                    Device::Time => Answer::Time(TimeState {
                        clock: WallTime::new(1_800_000_010_000, 120).unwrap(),
                    }),
                };
                self.answer(id, Ok(answer));
            }
        }
    }

    fn step(&mut self, event: Event) {
        let mut events = vec![event];
        while let Some(event) = events.pop() {
            for effect in self.phone.step(event) {
                if let Effect::Store { id, text } = &effect {
                    let ok = self.disk_works;
                    if ok {
                        self.disk.retain(|old| old.id != text.id);
                        self.disk.push(text.clone());
                    }
                    events.push(Event::Stored { id: *id, ok });
                }
                self.out.push(effect);
            }
        }
    }

    fn answer(&mut self, id: u64, result: Result<Answer, Error>) {
        let at = self.at;
        self.step(Event::Answered {
            id,
            body: Answered { at, result },
        });
    }

    fn report(&mut self, report: Report) {
        let at = self.at;
        self.step(Event::Reported {
            body: Reported { at, report },
        });
    }

    /// Takes this request out, and gives its number.
    fn find(&mut self, wanted: &Request) -> Option<u64> {
        let place = self
            .out
            .iter()
            .position(|e| matches!(e, Effect::Ask { request, .. } if request == wanted))?;
        match self.out.remove(place) {
            Effect::Ask { id, .. } => Some(id),
            _ => None,
        }
    }

    fn asked(&mut self, wanted: Request) -> u64 {
        self.find(&wanted)
            .unwrap_or_else(|| panic!("no {wanted:?} in {:#?}", self.out))
    }

    /// The last alarm that was asked for.
    fn alarm(&self) -> Option<Millis> {
        let alarms = self.out.iter().rev().filter_map(|effect| match effect {
            Effect::Ask {
                request: Request::WakeAt { at },
                ..
            } => Some(*at),
            _ => None,
        });
        alarms.clone().next().flatten()
    }

    fn wake_at(&mut self, at: Millis) {
        self.at = at;
        self.report(Report::WakeUp);
    }

    fn ask(&mut self, ask: Ask) -> Result<(), Refused> {
        self.asks += 1;
        let asked = self.asks;
        self.step(Event::Asked {
            screen: SCREEN,
            id: asked,
            ask,
        });
        let replies = self.out.iter().filter_map(|effect| match effect {
            Effect::Reply { id, body, .. } if *id == asked => Some(*body),
            _ => None,
        });
        let replies: Vec<_> = replies.collect();
        assert_eq!(replies.len(), 1, "one answer");
        replies[0]
    }

    /// What the screen was shown last.
    fn seen(&self) -> Snapshot {
        let mut shown = self.out.iter().rev().filter_map(|effect| match effect {
            Effect::Show { snapshot, .. } => Some(snapshot.clone()),
            _ => None,
        });
        let seen = shown.next().unwrap();
        assert_eq!(seen, self.phone.snapshot());
        seen
    }

    fn problems(&self) -> Vec<(Action, Why)> {
        let problems = self.seen().problems;
        problems.iter().map(|p| (p.action, p.why)).collect()
    }
}

fn battery(level: u8) -> Battery {
    Battery {
        level: Percent::new(level).unwrap(),
        charging: false,
    }
}

fn hang_up(id: u64) -> Request {
    Request::Calls(CallsRequest::HangUp { call: CallId(id) })
}

fn start() -> Request {
    Request::Calls(CallsRequest::Start {
        number: number("1"),
    })
}

fn taken(id: u64) -> Request {
    Request::Texts(TextsRequest::Taken { text: TextId(id) })
}

#[test]
fn a_phone_without_a_device_layer_starts_and_says_what_is_missing() {
    let mut rig = Rig::silent(Kept::default());
    assert_eq!(rig.seen().devices, Devices::all(Presence::Asking));
    let dial = Ask::Dial {
        number: number("1"),
    };
    let no = |device| Err(Refused::NoDevice(device));
    assert_eq!(rig.ask(dial.clone()), no(Device::Calls));
    for device in Device::ALL {
        let id = rig.asked(Request::state_of(device));
        rig.answer(id, Err(Error::Missing));
    }
    assert_eq!(rig.seen().devices, Devices::all(Presence::Missing));
    assert_eq!(rig.ask(dial), no(Device::Calls));
    assert_eq!(rig.ask(send("a")), no(Device::Texts));
    // Nothing is left to wait for.
    assert_eq!(rig.alarm(), None);

    // It comes, and is asked. It goes, and was here before.
    rig.report(Report::Here(Device::Calls));
    rig.answer_states(vec![], vec![]);
    assert_eq!(rig.seen().devices.calls, Presence::Here);
    rig.report(Report::Gone(Device::Calls));
    assert_eq!(rig.seen().devices.calls, Presence::Gone);
}

#[test]
fn a_call_that_nobody_answers_for_is_given_up() {
    let mut rig = Rig::new();
    rig.ask(Ask::Dial {
        number: number("1"),
    })
    .unwrap();
    rig.asked(start());
    assert_eq!(rig.alarm(), Some(Millis::secs(5)));
    // A second one has to wait for the first.
    let second = Ask::Dial {
        number: number("2"),
    };
    assert_eq!(rig.ask(second), Err(Refused::NotNow));
    rig.wake_at(Millis::secs(5));
    assert_eq!(rig.problems(), [(Action::Dial, Why::NoAnswer)]);
    // And then it asks how things really are.
    rig.answer_states(vec![], vec![]);
    let problem = rig.seen().problems[0].id;
    rig.ask(Ask::DismissProblem { problem }).unwrap();
    assert_eq!(rig.problems(), []);
    assert_eq!(
        rig.ask(Ask::DismissProblem { problem }),
        Err(Refused::Unknown)
    );
}

#[test]
fn a_lost_answer_is_no_problem_if_it_was_done() {
    let mut rig = Rig::new();
    rig.ask(Ask::Dial {
        number: number("1"),
    })
    .unwrap();
    rig.report(Report::Call(Call {
        direction: Direction::Out,
        ..call(1, CallState::Starting)
    }));
    rig.wake_at(Millis::secs(5));
    assert_eq!(rig.problems(), []);
    rig.asked(Request::state_of(Device::Calls));
}

#[test]
fn a_call_comes_in_while_another_is_started() {
    let dial = || Ask::Dial {
        number: number("1"),
    };
    // The other one was first, and the request met it.
    let mut rig = Rig::new();
    rig.ask(dial()).unwrap();
    rig.report(Report::Call(call(1, CallState::RingingHere)));
    let id = rig.asked(start());
    rig.answer(id, Err(Error::NotNow));
    assert_eq!(rig.problems(), [(Action::Dial, Why::Device(Error::NotNow))]);
    rig.ask(Ask::Answer { call: CallId(1) }).unwrap();

    // Ours was first. It can't be held yet, so it has to go before the other one can be answered.
    let mut rig = Rig::new();
    rig.ask(dial()).unwrap();
    let id = rig.asked(start());
    rig.answer(id, Ok(Answer::CallStarted { call: CallId(1) }));
    let ours = |state| {
        Report::Call(Call {
            direction: Direction::Out,
            ..call(1, state)
        })
    };
    rig.report(ours(CallState::Starting));
    rig.report(Report::Call(call(2, CallState::RingingHere)));
    let answer = || Ask::Answer { call: CallId(2) };
    assert_eq!(rig.ask(answer()), Err(Refused::NotNow));
    rig.ask(Ask::HangUp { call: CallId(1) }).unwrap();
    let reason = EndReason::HungUpHere;
    rig.report(ours(CallState::Ended { reason }));
    rig.ask(answer()).unwrap();
}

#[test]
fn hanging_up_goes_on_until_it_works() {
    let mut rig = Rig::new();
    rig.report(Report::Call(call(1, ACTIVE)));
    rig.ask(Ask::HangUp { call: CallId(1) }).unwrap();
    let mut at = Millis(0);
    for _ in 0..3 {
        let id = rig.asked(hang_up(1));
        rig.answer(id, Err(Error::Failed));
        assert_eq!(
            rig.problems(),
            [(Action::HangUp, Why::Device(Error::Failed))]
        );
        at = at.plus(Millis::secs(5));
        rig.wake_at(at);
        rig.answer_states(vec![call(1, ACTIVE)], vec![]);
    }
    let id = rig.asked(hang_up(1));
    rig.answer(id, Ok(Answer::Done));
    let reason = EndReason::HungUpHere;
    rig.report(Report::Call(call(1, CallState::Ended { reason })));
    let seen = rig.seen();
    assert_eq!(seen.calls, []);
    let ended = seen.last_ended.unwrap();
    assert_eq!((ended.reason, ended.seconds), (Some(reason), Some(15)));
}

#[test]
fn a_call_ends_for_the_user_even_if_the_device_says_nothing_any_more() {
    let mut rig = Rig::new();
    rig.report(Report::Call(call(1, ACTIVE)));
    rig.ask(Ask::HangUp { call: CallId(1) }).unwrap();
    for n in 1..=3 {
        assert_eq!(rig.seen().calls.len(), 1);
        rig.wake_at(Millis::secs(n * 5));
    }
    let seen = rig.seen();
    assert_eq!((seen.calls.len(), seen.devices.calls), (0, Presence::Gone));
    let ended = seen.last_ended.unwrap();
    assert_eq!((ended.reason, ended.seconds), (None, Some(15)));
    // It is still asked. When it speaks again, the truth is shown, and the user still wants it to end.
    for _ in 0..3 {
        rig.find(&Request::state_of(Device::Calls));
    }
    rig.wake_at(Millis::secs(20));
    rig.answer_states(vec![call(1, ACTIVE)], vec![]);
    let seen = rig.seen();
    assert_eq!((seen.calls.len(), seen.devices.calls), (1, Presence::Here));
    assert_eq!(seen.last_ended, None);
    assert_eq!(
        rig.find(&hang_up(1))
            .iter()
            .chain(&rig.find(&hang_up(1)))
            .count(),
        2
    );
}

#[test]
fn a_call_that_is_not_in_the_whole_state_is_over() {
    let mut rig = Rig::new();
    rig.report(Report::Call(call(1, ACTIVE)));
    rig.ask(Ask::Hold { call: CallId(1) }).unwrap();
    rig.wake_at(Millis::secs(5));
    assert_eq!(rig.problems(), [(Action::Hold, Why::NoAnswer)]);
    rig.answer_states(vec![], vec![]);
    let seen = rig.seen();
    assert_eq!(seen.calls, []);
    assert_eq!(seen.last_ended.unwrap().reason, None);
}

#[test]
fn what_cannot_be_is_not_believed() {
    let mut rig = Rig::new();
    rig.report(Report::Call(call(1, ACTIVE)));
    rig.report(Report::Call(call(2, ACTIVE)));
    assert_eq!(rig.seen().calls.len(), 1);
    // It asks, hears nonsense again, and keeps what it had.
    rig.answer_states(vec![call(1, ACTIVE), call(2, ACTIVE)], vec![]);
    assert_eq!(rig.seen().calls.len(), 1);
    rig.wake_at(Millis::secs(5));
    let held = CallState::OnHold { since: Millis(0) };
    rig.answer_states(vec![call(1, held), call(2, ACTIVE)], vec![]);
    assert_eq!(rig.seen().calls.len(), 2);
}

#[test]
fn a_text_is_taken_only_when_it_is_stored() {
    let mut rig = Rig::new();
    rig.disk_works = false;
    rig.report(Report::Texts(TextsReport::Received(text_in(1, "hello"))));
    assert_eq!(rig.seen().threads[0].messages[0].body, "hello");
    assert_eq!(rig.problems(), [(Action::Store, Why::Disk)]);
    assert_eq!(rig.find(&taken(1)), None);
    rig.wake_at(Millis::secs(5));
    assert_eq!(rig.find(&taken(1)), None);
    rig.disk_works = true;
    rig.wake_at(Millis::secs(10));
    let id = rig.asked(taken(1));
    // The device didn't do it. So it is told again, and the text isn't there twice.
    rig.answer(id, Err(Error::Failed));
    rig.wake_at(Millis::secs(15));
    rig.answer_states(vec![], vec![text_in(1, "hello")]);
    rig.asked(taken(1));
    assert_eq!(rig.seen().threads[0].messages.len(), 1);
    assert_eq!(rig.disk.len(), 1);
}

#[test]
fn a_text_that_comes_before_the_state_is_known_is_not_lost() {
    let mut rig = Rig::silent(Kept::default());
    rig.report(Report::Texts(TextsReport::Received(text_in(1, "a"))));
    rig.answer_states(vec![], vec![text_in(1, "a")]);
    rig.asked(taken(1));
    assert_eq!(rig.seen().threads[0].messages.len(), 1);
}

fn send(body: &str) -> Ask {
    Ask::SendText {
        to: number("1"),
        body: body.into(),
    }
}

fn sending(body: &str) -> Request {
    Request::Texts(TextsRequest::Send {
        to: number("1"),
        body: body.into(),
    })
}

/// The state of the newest text.
fn state(rig: &Rig) -> MessageState {
    rig.seen().threads[0].messages.last().unwrap().state
}

#[test]
fn a_text_that_cannot_be_stored_is_refused_and_forgotten() {
    let mut rig = Rig::new();
    rig.disk_works = false;
    assert_eq!(rig.ask(send("a")), Err(Refused::NotStored));
    assert_eq!(rig.seen().threads, []);
    rig.disk_works = true;
    rig.wake_at(Millis::secs(5));
    assert_eq!((rig.find(&sending("a")), rig.disk.len()), (None, 0));

    // One that failed stays as it was when it can't be stored that it is sent again.
    rig.ask(send("b")).unwrap();
    let id = rig.asked(sending("b"));
    rig.answer(id, Err(Error::NoNetwork));
    let before = rig.seen().threads;
    let message = before[0].messages[0].id;
    assert_eq!(state(&rig), MessageState::Failed);
    rig.at = Millis::secs(9);
    rig.disk_works = false;
    let again = Ask::SendAgain { message };
    assert_eq!(rig.ask(again.clone()), Err(Refused::NotStored));
    assert_eq!(rig.seen().threads, before);
    assert_eq!(rig.find(&sending("b")), None);
    rig.disk_works = true;
    rig.ask(again).unwrap();
    rig.asked(sending("b"));
    assert_eq!(rig.disk[0].state, MessageState::Sending);
    // A phone that is stopped now doesn't know what became of it.
    let kept = Kept {
        texts: rig.disk.clone(),
        ..Kept::default()
    };
    let state = Phone::new(kept).snapshot().threads[0].messages[0].state;
    assert_eq!(state, MessageState::Unknown);
}

/// Turned off while the disk was still busy with the text.
#[test]
fn no_text_is_sent_while_the_phone_is_off() {
    let mut rig = Rig::new();
    let asked = |id, ask| Event::Asked {
        screen: SCREEN,
        id,
        ask,
    };
    let effects = rig.phone.step(asked(101, send("a")));
    let store = effects.iter().find_map(|effect| match effect {
        Effect::Store { id, .. } => Some(*id),
        _ => None,
    });
    rig.phone.step(asked(102, Ask::TurnOff));
    let id = store.unwrap();
    rig.step(Event::Stored { id, ok: true });
    assert_eq!(rig.find(&sending("a")), None);
    rig.ask(Ask::TurnOn).unwrap();
    assert_eq!(rig.find(&sending("a")), None);
    assert_eq!(state(&rig), MessageState::Failed);
}

#[test]
fn a_late_answer_still_says_which_text_it_was() {
    let mut rig = Rig::new();
    rig.ask(send("a")).unwrap();
    let id = rig.asked(sending("a"));
    // The device is silent for so long that it counts as gone.
    for secs in [30, 35, 40] {
        rig.wake_at(Millis::secs(secs));
    }
    assert_eq!(rig.seen().devices.texts, Presence::Gone);
    assert_eq!(state(&rig), MessageState::Unknown);
    rig.answer(id, Ok(Answer::TextSent { text: TextId(3) }));
    assert_eq!(state(&rig), MessageState::Sent);
    rig.report(Report::Texts(TextsReport::Delivered { text: TextId(3) }));
    assert_eq!(state(&rig), MessageState::Delivered);

    // It can also be a no. Then it is safe to send it again, and the old answer means nothing any more.
    let mut rig = Rig::new();
    rig.ask(send("a")).unwrap();
    let id = rig.asked(sending("a"));
    rig.wake_at(Millis::secs(30));
    rig.answer(id, Err(Error::Failed));
    assert_eq!(state(&rig), MessageState::Failed);

    let mut rig = Rig::new();
    rig.ask(send("a")).unwrap();
    let first = rig.asked(sending("a"));
    rig.wake_at(Millis::secs(30));
    let message = rig.seen().threads[0].messages[0].id;
    rig.ask(Ask::SendAgain { message }).unwrap();
    let second = rig.asked(sending("a"));
    rig.answer(first, Err(Error::Failed));
    assert_eq!(state(&rig), MessageState::Sending);
    rig.answer(second, Ok(Answer::TextSent { text: TextId(4) }));
    assert_eq!(state(&rig), MessageState::Sent);
}

#[test]
fn what_no_phone_wrote_is_left_out_and_numbers_never_repeat() {
    let text = |id: u64, with: Sender, body: &str, state| Text {
        id: MessageId(id),
        with,
        body: body.into(),
        time: None,
        state,
        read: true,
        device: None,
    };
    let one = || Sender::Number(number("1"));
    let came = MessageState::Received;
    let long = "\u{1}".repeat(200_000);
    let phone = Phone::new(Kept {
        texts: vec![
            text(1, one(), "good", came),
            text(2, one(), &long, came),
            text(3, Sender::Name("Bank".into()), "a", MessageState::Failed),
            text(4, Sender::Name("B".repeat(200_000)), "a", came),
            text(u64::MAX, one(), "a", came),
        ],
        ..Kept::default()
    });
    let seen = phone.snapshot();
    wire::encode(&seen).unwrap();
    let bodies: Vec<_> = seen.threads.iter().flat_map(|t| &t.messages).collect();
    assert_eq!(bodies.len(), 1);

    // The next ones get the numbers after the highest good one.
    let mut rig = Rig::new();
    rig.phone = phone;
    rig.step(Event::ScreenCame { screen: SCREEN });
    rig.step(Event::DevicesCame);
    rig.answer_states(vec![], vec![text_in(1, "b"), text_in(2, "c")]);
    let ids: Vec<u64> = rig.disk.iter().map(|text| text.id.0).collect();
    assert_eq!(ids, [5, 6]);

    // When there are no more, a text stays with the device, and none replaces another.
    let highest = 1_000_000_000_000_000;
    let mut rig = Rig::silent(Kept {
        last_text: highest - 1,
        ..Kept::default()
    });
    rig.answer_states(vec![], vec![text_in(1, "b"), text_in(2, "c")]);
    assert_eq!(rig.disk.len(), 1);
    rig.asked(taken(1));
    assert_eq!(rig.find(&taken(2)), None);
    assert_eq!(rig.problems(), [(Action::Store, Why::Disk)]);
    assert_eq!(rig.ask(send("a")), Err(Refused::NotStored));
}

#[test]
fn a_device_that_never_answers_does_not_keep_the_user_waiting() {
    let mut rig = Rig::silent(Kept::default());
    rig.wake_at(Millis::secs(5));
    assert_eq!(rig.seen().devices, Devices::all(Presence::Asking));
    rig.wake_at(Millis::secs(10));
    assert_eq!(rig.seen().devices, Devices::all(Presence::Missing));
    // It is asked all the same. And when it was here once, it is gone.
    rig.out.retain(|e| !matches!(e, Effect::Ask { .. }));
    rig.wake_at(Millis::secs(15));
    rig.answer_states(vec![], vec![]);
    assert_eq!(rig.seen().devices, Devices::all(Presence::Here));
    rig.step(Event::DevicesLeft);
    rig.step(Event::DevicesCame);
    for secs in [20, 25] {
        assert_eq!(rig.seen().devices, Devices::all(Presence::Asking));
        rig.wake_at(Millis::secs(secs));
    }
    assert_eq!(rig.seen().devices, Devices::all(Presence::Gone));
}

#[test]
fn alarms_without_an_answer_do_not_pile_up() {
    let mut rig = Rig::new();
    for _ in 0..50 {
        rig.step(Event::Nudge);
    }
    let asked = rig.out.iter().filter(|effect| {
        matches!(
            effect,
            Effect::Ask {
                request: Request::WakeAt { .. },
                ..
            }
        )
    });
    assert!(asked.count() >= 50);
    // What it remembers can't be seen in another way.
    assert_eq!(format!("{:?}", rig.phone).matches("what: Alarm").count(), 1);
}

#[test]
fn a_text_is_given_more_time_and_then_nobody_knows() {
    let mut rig = Rig::new();
    assert_eq!(rig.ask(send("")), Err(Refused::BadText));
    let long = "š".repeat(MAX_TEXT + 1);
    assert_eq!(rig.ask(send(&long)), Err(Refused::BadText));
    rig.ask(send(&long[2..])).unwrap();
    rig.wake_at(Millis::secs(29));
    assert_eq!(state(&rig), MessageState::Sending);
    rig.wake_at(Millis::secs(30));
    assert_eq!(state(&rig), MessageState::Unknown);
    assert_eq!(rig.problems(), [(Action::SendText, Why::NoAnswer)]);
}

#[test]
fn a_lost_alarm_is_set_again() {
    let mut rig = Rig::new();
    let wake = |rig: &mut Rig| {
        let at = rig.alarm();
        rig.asked(Request::WakeAt { at })
    };
    // Only what comes from now on matters.
    rig.out.clear();
    assert!(rig.phone.wants_nudge());
    rig.step(Event::Nudge);
    let id = wake(&mut rig);
    rig.answer(id, Err(Error::Failed));
    assert!(rig.phone.wants_nudge());
    rig.step(Event::Nudge);
    let id = wake(&mut rig);
    rig.answer(id, Ok(Answer::Done));
    assert!(!rig.phone.wants_nudge());
}

#[test]
fn an_idle_phone_wakes_once_a_minute_and_a_call_once_a_second() {
    let mut rig = Rig::new();
    let clock = rig.seen().clock.unwrap();
    assert_eq!(clock.second, 0);
    let full = rig.alarm().unwrap();
    assert!(full <= Millis::secs(60));
    rig.wake_at(full);
    assert_eq!(rig.alarm(), Some(full.plus(Millis::secs(60))));
    assert_eq!(rig.seen().clock.unwrap().minute, (clock.minute + 1) % 60);

    let since = rig.at;
    rig.at = since.plus(Millis(1700));
    rig.report(Report::Call(call(1, CallState::Active { since })));
    let seconds = |rig: &Rig| match rig.seen().calls[0].state {
        ShownState::Active { seconds } => seconds,
        other => panic!("{other:?}"),
    };
    assert_eq!(seconds(&rig), 1);
    assert_eq!(rig.alarm(), Some(since.plus(Millis::secs(2))));
    rig.wake_at(since.plus(Millis::secs(2)));
    assert_eq!(seconds(&rig), 2);
}

#[test]
fn an_empty_battery_turns_it_off() {
    let mut rig = Rig::new();
    rig.report(Report::Call(call(1, ACTIVE)));
    rig.report(Report::Battery(battery(0)));
    let seen = rig.seen();
    assert_eq!((seen.power, seen.calls.len()), (Power::Off, 0));
    rig.asked(hang_up(1));
    // Whoever calls now is not let in, a text stays with the device, and nothing ticks.
    rig.report(Report::Call(call(2, CallState::RingingHere)));
    rig.asked(hang_up(2));
    rig.report(Report::Texts(TextsReport::Received(text_in(1, "a"))));
    assert_eq!(rig.find(&taken(1)), None);
    assert_eq!(rig.ask(Ask::TurnOff), Err(Refused::Off));
    assert_eq!(rig.ask(Ask::TurnOn), Err(Refused::Off));

    // Power alone doesn't turn it on, but lets the user do it.
    rig.report(Report::Battery(Battery {
        charging: true,
        ..battery(0)
    }));
    assert_eq!(rig.seen().power, Power::Off);
    rig.ask(Ask::TurnOn).unwrap();
    assert_eq!(rig.seen().power, Power::On);
    assert_eq!(rig.ask(Ask::TurnOn), Err(Refused::NotNow));
    rig.answer_states(vec![], vec![text_in(1, "a")]);
    assert_eq!(rig.seen().threads[0].unread, 1);
}

#[test]
fn the_most_a_phone_can_show_fits_into_a_line() {
    let texts = (0..2000).map(|n| Text {
        id: MessageId(n),
        with: Sender::Name(format!("{:\u{1}>60}", n % 70)),
        body: "\u{1}".repeat(MAX_TEXT),
        time: None,
        state: MessageState::Received,
        read: false,
        device: None,
    });
    let contacts = (0..1000).map(|n| Contact {
        name: "\u{1}".repeat(200),
        number: number(&format!("{n:080}")),
    });
    let phone = Phone::new(Kept {
        contacts: contacts.collect(),
        texts: texts.collect(),
        last_text: 0,
    });
    let seen = phone.snapshot();
    assert_eq!(seen.contacts.len(), MAX_CONTACTS);
    assert_eq!(seen.threads.len(), MAX_THREADS);
    assert!(seen.threads.iter().all(|thread| thread.has_more));
    assert!(
        seen.threads
            .iter()
            .all(|thread| !thread.messages.is_empty())
    );
    wire::encode(&seen).unwrap();
}

#[test]
fn threads_show_the_newest_last_and_count_what_is_unread() {
    let text = |n: u64, with: &str| Text {
        id: MessageId(n),
        with: Sender::Number(number(with)),
        body: n.to_string(),
        time: None,
        state: MessageState::Received,
        read: n < 100,
        device: None,
    };
    let mut texts: Vec<Text> = (1..=150).map(|n| text(n, "1")).collect();
    texts.insert(0, text(0, "2"));
    let contacts = [("zane", "1"), ("Anna", "3"), ("Jānis", "2")];
    let contacts = contacts.map(|(name, n)| Contact {
        name: name.into(),
        number: number(n),
    });
    let phone = Phone::new(Kept {
        contacts: contacts.into(),
        texts,
        last_text: 200,
    });
    let seen = phone.snapshot();
    let names: Vec<_> = seen.contacts.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Anna", "Jānis", "zane"]);
    let [first, second] = seen.threads.as_slice() else {
        panic!("{:?}", seen.threads);
    };
    assert_eq!(first.name.as_deref(), Some("zane"));
    assert_eq!((first.unread, first.has_more), (51, true));
    // 100 in all, and one of them is in the other thread.
    let ids: Vec<_> = first.messages.iter().map(|message| message.id.0).collect();
    assert_eq!(ids, (52..=150).collect::<Vec<_>>());
    assert_eq!((second.messages.len(), second.has_more), (1, false));
}
