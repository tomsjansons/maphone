//! What happens in the world, step by step. Every message also goes through `Order`.
use device_api::*;
use sim_api::*;
use world::{Effect, Event, Start, World};

const PHONE: u64 = 1;
const SIM: u64 = 2;

struct Play {
    world: World,
    order: Order,
    last_id: u64,
    /// What the phone was told since the last look.
    told: Vec<(u64, Report)>,
}

type Reply = Result<WorldDone, WorldProblem>;

impl Play {
    fn new() -> Self {
        let clock = WallTime::new(1_799_046_000_000, 120).unwrap();
        let mut world = World::new(Start {
            mode: ClockMode::Manual,
            clock,
            started: 5,
        });
        world.step(Event::PhoneCame { link: PHONE });
        let mut play = Self {
            world,
            order: Order::new(),
            last_id: 0,
            told: vec![],
        };
        for device in Device::ALL {
            play.ask(Request::state_of(device)).unwrap();
        }
        play
    }

    fn step(&mut self, event: Event) -> (Option<Answered>, Option<Reply>) {
        let (mut answer, mut reply) = (None, None);
        for effect in self.world.step(event) {
            match effect {
                Effect::Answer { id, body, .. } => {
                    self.order.answered(id, &body).unwrap();
                    answer = Some(body);
                }
                Effect::Report { body, .. } => {
                    self.order.reported(&body).unwrap();
                    self.told.push((body.at.0, body.report));
                }
                Effect::Reply { body, .. } => reply = Some(body),
                Effect::Show { .. } | Effect::Ignored { .. } => {}
            }
        }
        self.order.settled().unwrap();
        (answer, reply)
    }

    /// The phone asks, and gets an answer or none.
    fn try_ask(&mut self, request: Request) -> Option<Result<Answer, Error>> {
        self.last_id += 1;
        self.order.asked(self.last_id, &request).unwrap();
        self.step(Event::Asked {
            link: PHONE,
            id: self.last_id,
            request,
        })
        .0
        .map(|answered| answered.result)
    }

    fn ask(&mut self, request: Request) -> Result<Answer, Error> {
        self.try_ask(request).expect("an answer")
    }

    fn calls(&mut self, request: CallsRequest) -> Result<Answer, Error> {
        self.ask(Request::Calls(request))
    }

    fn dial(&mut self, number: &str) -> CallId {
        let number = PhoneNumber::new(number).unwrap();
        match self.calls(CallsRequest::Start { number }) {
            Ok(Answer::CallStarted { call }) => call,
            other => panic!("{other:?}"),
        }
    }

    fn command(&mut self, command: WorldCommand) -> Reply {
        self.step(Event::Command {
            link: SIM,
            id: 1,
            command,
        })
        .1
        .expect("a reply")
    }

    fn call_from(&mut self, who: &str) -> CallId {
        match self.command(WorldCommand::CallFrom {
            who: Who::from_word(who),
        }) {
            Ok(WorldDone::Calling { call, .. }) => call,
            other => panic!("{other:?}"),
        }
    }

    fn text_from(&mut self, who: &str, body: &str) -> Reply {
        self.command(WorldCommand::TextFrom {
            who: Who::from_word(who),
            body: body.into(),
        })
    }

    fn other_side(&mut self, does: OtherSide) -> Reply {
        self.command(WorldCommand::OtherSide { who: None, does })
    }

    /// Lets time pass as `sim` does: from one due thing to the next.
    fn pass(&mut self, secs: u64) {
        let mut next = WorldCommand::TimeBy {
            by: Millis::secs(secs),
        };
        loop {
            match self.command(next) {
                Ok(WorldDone::Time { at, target, .. }) if at < target => {
                    next = WorldCommand::TimeTo { at: target }
                }
                Ok(WorldDone::Time { .. }) => return,
                other => panic!("{other:?}"),
            }
        }
    }

    /// The states of calls that were told since the last look, with the second they came.
    fn states(&mut self) -> Vec<(u64, u64, CallState)> {
        let told = std::mem::take(&mut self.told);
        told.into_iter()
            .filter_map(|(at, report)| match report {
                Report::Call(call) => Some((at / 1000, call.id.0, call.state)),
                _ => None,
            })
            .collect()
    }

    fn texts(&mut self) -> Vec<(u64, TextsReport)> {
        let told = std::mem::take(&mut self.told);
        told.into_iter()
            .filter_map(|(at, report)| match report {
                Report::Texts(text) => Some((at / 1000, text)),
                _ => None,
            })
            .collect()
    }

    fn send(&mut self, to: &str, body: &str) -> Result<Answer, Error> {
        self.ask(Request::Texts(TextsRequest::Send {
            to: PhoneNumber::new(to).unwrap(),
            body: body.into(),
        }))
    }
}

const ANNA: &str = "+99900000001";
const MUM: &str = "+99900000002";
const DAD: &str = "+99900000003";
const JANIS: &str = "+99900000004";
const WORK: &str = "+99900000005";

fn active(since: u64) -> CallState {
    CallState::Active {
        since: Millis::secs(since),
    }
}
fn on_hold(since: u64) -> CallState {
    CallState::OnHold {
        since: Millis::secs(since),
    }
}
fn ended(reason: EndReason) -> CallState {
    CallState::Ended { reason }
}
use CallState::{RingingHere, RingingThere, Starting};
use EndReason::*;

#[test]
fn anna_answers_after_3_seconds() {
    let mut play = Play::new();
    let call = play.dial(ANNA);
    play.pass(10);
    assert_eq!(
        play.states(),
        [(0, 1, Starting), (1, 1, RingingThere), (3, 1, active(3))]
    );
    play.calls(CallsRequest::HangUp { call }).unwrap();
    assert_eq!(play.states(), [(10, 1, ended(HungUpHere))]);
}

#[test]
fn mum_hangs_up_after_30_seconds() {
    let mut play = Play::new();
    play.dial(MUM);
    play.pass(60);
    let expected = [
        (0, 1, Starting),
        (1, 1, RingingThere),
        (8, 1, active(8)),
        (38, 1, ended(HungUpThere)),
    ];
    assert_eq!(play.states(), expected);
}

#[test]
fn dad_refuses_and_sends_a_text() {
    let mut play = Play::new();
    play.dial(DAD);
    play.pass(5);
    assert_eq!(
        play.states(),
        [
            (0, 1, Starting),
            (1, 1, RingingThere),
            (4, 1, ended(Refused))
        ]
    );
    play.pass(5);
    let texts = play.texts();
    assert!(
        matches!(&texts[..], [(6, TextsReport::Received(IncomingText { from: Sender::Number(n), .. }))] if n.as_str() == DAD),
        "{texts:?}"
    );
}

#[test]
fn janis_is_busy() {
    let mut play = Play::new();
    play.dial(JANIS);
    play.pass(5);
    assert_eq!(play.states(), [(0, 1, Starting), (2, 1, ended(Busy))]);
}

#[test]
fn work_never_answers() {
    let mut play = Play::new();
    play.dial(WORK);
    play.pass(3600);
    assert_eq!(
        play.states(),
        [
            (0, 1, Starting),
            (1, 1, RingingThere),
            (60, 1, ended(NoAnswer))
        ]
    );
}

#[test]
fn a_number_nobody_has_fails_at_once() {
    let mut play = Play::new();
    play.dial("12345");
    assert_eq!(play.states(), [(0, 1, Starting), (0, 1, ended(Failed))]);
}

#[test]
fn emergency_answers_and_is_marked_as_made_up() {
    let mut play = Play::new();
    play.dial("112");
    play.pass(2);
    assert_eq!(play.states().last(), Some(&(2, 1, active(2))));
    let people = world::people();
    let emergency = people
        .iter()
        .find(|person| person.number.as_str() == "112")
        .unwrap();
    assert!(emergency.name.contains("made up") && emergency.when_called.contains("Made up"));
}

#[test]
fn without_network_a_call_ends_at_once() {
    let mut play = Play::new();
    play.command(WorldCommand::Network(Coverage::None)).unwrap();
    play.dial(ANNA);
    assert_eq!(play.states(), [(0, 1, Starting), (0, 1, ended(NoNetwork))]);
}

#[test]
fn every_state_can_be_hung_up() {
    for (wait, state) in [(0, Starting), (1, RingingThere), (3, active(3))] {
        let mut play = Play::new();
        let call = play.dial(ANNA);
        play.pass(wait);
        assert_eq!(play.order.calls()[0].state, state);
        play.calls(CallsRequest::HangUp { call }).unwrap();
        assert_eq!(play.states().last(), Some(&(wait, 1, ended(HungUpHere))));
        assert_eq!(
            play.calls(CallsRequest::HangUp { call }),
            Err(Error::Unknown)
        );
    }
    let mut play = Play::new();
    let call = play.call_from("mum");
    play.calls(CallsRequest::HangUp { call }).unwrap();
    assert_eq!(
        play.states(),
        [(0, 1, RingingHere), (0, 1, ended(HungUpHere))]
    );
    let call = play.call_from("mum");
    play.calls(CallsRequest::Answer { call }).unwrap();
    play.calls(CallsRequest::Hold { call }).unwrap();
    play.calls(CallsRequest::HangUp { call }).unwrap();
    assert_eq!(play.states().last(), Some(&(0, 2, ended(HungUpHere))));
}

#[test]
fn hold_and_resume_keep_the_start() {
    let mut play = Play::new();
    let call = play.call_from("anna");
    play.pass(2);
    play.calls(CallsRequest::Answer { call }).unwrap();
    play.pass(5);
    play.calls(CallsRequest::Hold { call }).unwrap();
    assert_eq!(play.calls(CallsRequest::Hold { call }), Err(Error::NotNow));
    let tone = Tone::new('5').unwrap();
    assert_eq!(
        play.calls(CallsRequest::Tone { call, tone }),
        Err(Error::NotNow)
    );
    play.pass(5);
    play.calls(CallsRequest::Resume { call }).unwrap();
    assert_eq!(
        play.calls(CallsRequest::Tone { call, tone }),
        Ok(Answer::Done)
    );
    let expected = [
        (0, 1, RingingHere),
        (2, 1, active(2)),
        (7, 1, on_hold(2)),
        (12, 1, active(2)),
    ];
    assert_eq!(play.states(), expected);
}

#[test]
fn a_caller_gives_up() {
    let mut play = Play::new();
    play.call_from("hidden");
    play.pass(100);
    assert_eq!(
        play.states(),
        [(0, 1, RingingHere), (45, 1, ended(HungUpThere))]
    );
}

#[test]
fn the_other_side_does_things_on_command() {
    let mut play = Play::new();
    assert_eq!(
        play.other_side(OtherSide::HangsUp),
        Err(WorldProblem::NoCall)
    );
    play.dial(WORK);
    assert_eq!(
        play.other_side(OtherSide::LosesLine),
        Err(WorldProblem::NotNow(Starting))
    );
    play.other_side(OtherSide::Answers).unwrap();
    assert_eq!(
        play.states(),
        [(0, 1, Starting), (0, 1, RingingThere), (0, 1, active(0))]
    );
    assert_eq!(
        play.other_side(OtherSide::Answers),
        Err(WorldProblem::NotNow(active(0)))
    );
    play.pass(100);
    play.other_side(OtherSide::LosesLine).unwrap();
    assert_eq!(play.states(), [(100, 1, ended(LineLost))]);

    play.dial(ANNA);
    let refused = play.other_side(OtherSide::HangsUp);
    assert!(
        matches!(refused, Ok(WorldDone::Call { state, .. }) if state == ended(Refused)),
        "{refused:?}"
    );
    play.call_from("mum");
    let gave_up = play.other_side(OtherSide::HangsUp);
    assert!(
        matches!(gave_up, Ok(WorldDone::Call { state, .. }) if state == ended(HungUpThere)),
        "{gave_up:?}"
    );
}

#[test]
fn a_second_call_waits_and_answering_it_holds_the_first() {
    let mut play = Play::new();
    let first = play.call_from("mum");
    play.calls(CallsRequest::Answer { call: first }).unwrap();
    let second = play.call_from("anna");
    play.pass(1);
    play.states();
    play.calls(CallsRequest::Answer { call: second }).unwrap();
    assert_eq!(play.states(), [(1, 1, on_hold(0)), (1, 2, active(1))]);
    // And back again.
    play.calls(CallsRequest::Resume { call: first }).unwrap();
    assert_eq!(play.states(), [(1, 2, on_hold(1)), (1, 1, active(0))]);
    assert_eq!(
        play.calls(CallsRequest::Hold { call: first }),
        Err(Error::TooManyCalls)
    );

    // One active, one on hold, one waiting: that is all the network can do.
    let third = play.call_from("dad");
    assert_eq!(
        play.calls(CallsRequest::Answer { call: third }),
        Err(Error::TooManyCalls)
    );
    let fourth = play.command(WorldCommand::CallFrom {
        who: Who::from_word("work"),
    });
    assert_eq!(fourth, Err(WorldProblem::Busy));
    assert!(
        matches!(play.other_side(OtherSide::HangsUp), Err(WorldProblem::WhichCall(all)) if all.len() == 3)
    );
    let mum = WorldCommand::OtherSide {
        who: Some(Who::from_word("MUM")),
        does: OtherSide::HangsUp,
    };
    play.command(mum).unwrap();
    play.calls(CallsRequest::Answer { call: third }).unwrap();
    assert_eq!(play.order.calls().len(), 2);
}

#[test]
fn hold_and_resume_wait_while_another_call_rings() {
    // A real modem has one command for these and for answering, so it would answer.
    let mut play = Play::new();
    let first = play.call_from("mum");
    play.calls(CallsRequest::Answer { call: first }).unwrap();
    let hold = CallsRequest::Hold { call: first };
    let resume = CallsRequest::Resume { call: first };
    let second = play.call_from("anna");
    play.states();
    assert_eq!(play.calls(hold.clone()), Err(Error::NotNow));
    play.calls(CallsRequest::HangUp { call: second }).unwrap();
    play.calls(hold).unwrap();
    let third = play.call_from("dad");
    assert_eq!(play.calls(resume.clone()), Err(Error::NotNow));
    play.calls(CallsRequest::HangUp { call: third }).unwrap();
    play.calls(resume).unwrap();
    let expected = [
        (0, 2, ended(HungUpHere)),
        (0, 1, on_hold(0)),
        (0, 3, RingingHere),
        (0, 3, ended(HungUpHere)),
        (0, 1, active(0)),
    ];
    assert_eq!(play.states(), expected);
}

#[test]
fn calling_somebody_holds_the_active_call() {
    let mut play = Play::new();
    let first = play.call_from("mum");
    play.calls(CallsRequest::Answer { call: first }).unwrap();
    play.states();
    play.dial(ANNA);
    play.pass(3);
    let expected = [
        (0, 1, on_hold(0)),
        (0, 2, Starting),
        (1, 2, RingingThere),
        (3, 2, active(3)),
    ];
    assert_eq!(play.states(), expected);
    let number = PhoneNumber::new(MUM).unwrap();
    assert_eq!(
        play.calls(CallsRequest::Start { number }),
        Err(Error::TooManyCalls)
    );
}

#[test]
fn a_call_comes_in_at_the_moment_one_starts() {
    // The phone was first: the other one waits, and can be answered once the first is over or answered.
    let mut play = Play::new();
    let out = play.dial(ANNA);
    let come = play.call_from("mum");
    assert_eq!(
        play.calls(CallsRequest::Answer { call: come }),
        Err(Error::NotNow)
    );
    play.pass(3);
    play.calls(CallsRequest::Answer { call: come }).unwrap();
    assert_eq!(
        play.order
            .calls()
            .iter()
            .map(|c| c.state)
            .collect::<Vec<_>>(),
        [on_hold(3), active(3)]
    );
    play.calls(CallsRequest::HangUp { call: out }).unwrap();

    // The caller was first, and the phone didn't know yet.
    let mut play = Play::new();
    play.call_from("mum");
    let number = PhoneNumber::new(ANNA).unwrap();
    assert_eq!(
        play.calls(CallsRequest::Start { number }),
        Err(Error::NotNow)
    );
    assert_eq!(play.states(), [(0, 1, RingingHere)]);
}

#[test]
fn who_is_called_at_the_same_moment_is_busy() {
    let mut play = Play::new();
    play.dial(MUM);
    let mum = play.command(WorldCommand::CallFrom {
        who: Who::from_word(MUM),
    });
    assert_eq!(mum, Err(WorldProblem::AlreadyTalking("Mum".into())));
}

#[test]
fn losing_the_network_ends_all_calls_with_the_right_reason() {
    let mut play = Play::new();
    let first = play.call_from("mum");
    play.calls(CallsRequest::Answer { call: first }).unwrap();
    play.dial(ANNA);
    play.call_from("dad");
    play.pass(1);
    play.states();
    play.command(WorldCommand::Network(Coverage::None)).unwrap();
    assert_eq!(
        play.states(),
        [
            (1, 1, ended(LineLost)),
            (1, 2, ended(NoNetwork)),
            (1, 3, ended(LineLost))
        ]
    );
    let call = play.command(WorldCommand::CallFrom {
        who: Who::from_word("mum"),
    });
    assert_eq!(call, Err(WorldProblem::NoNetwork));
}

#[test]
fn a_restarted_phone_finds_the_call() {
    let mut play = Play::new();
    let call = play.call_from("mum");
    play.pass(1);
    play.calls(CallsRequest::Answer { call }).unwrap();
    play.step(Event::PhoneLeft { link: PHONE });
    play.pass(10);
    play.step(Event::PhoneCame { link: PHONE });
    play.order = Order::new();
    let Ok(Answer::Calls(state)) = play.calls(CallsRequest::State) else {
        panic!()
    };
    assert_eq!((state.calls[0].id, state.calls[0].state), (call, active(1)));
    play.calls(CallsRequest::HangUp { call }).unwrap();
}

#[test]
fn a_phone_without_modem() {
    let mut play = Play::new();
    play.call_from("mum");
    play.command(WorldCommand::Device {
        device: Device::Calls,
        here: false,
    })
    .unwrap();
    assert_eq!(play.told.last(), Some(&(0, Report::Gone(Device::Calls))));
    assert_eq!(
        play.states(),
        [(0, 1, RingingHere), (0, 1, ended(LineLost))]
    );
    assert_eq!(play.calls(CallsRequest::State), Err(Error::Missing));
    let call = play.command(WorldCommand::CallFrom {
        who: Who::from_word("mum"),
    });
    assert_eq!(call, Err(WorldProblem::Missing(Device::Calls)));
    play.command(WorldCommand::Device {
        device: Device::Calls,
        here: true,
    })
    .unwrap();
    assert_eq!(
        play.calls(CallsRequest::State),
        Ok(Answer::Calls(CallsState::default()))
    );
}

#[test]
fn every_device_can_be_missing() {
    for device in Device::ALL {
        let mut play = Play::new();
        play.command(WorldCommand::Device {
            device,
            here: false,
        })
        .unwrap();
        assert_eq!(play.ask(Request::state_of(device)), Err(Error::Missing));
        play.told.clear();
        // Nobody is there to tell about changes.
        play.command(WorldCommand::Battery {
            level: Percent::ZERO,
        })
        .unwrap();
        play.command(WorldCommand::Network(Coverage::Slow)).unwrap();
        play.command(WorldCommand::SetClock(SetClock::TimeOfDay {
            hour: 7,
            minute: 0,
        }))
        .unwrap();
        assert!(
            play.told
                .iter()
                .all(|(_, report)| report.device() != Some(device)),
            "{device}: {:?}",
            play.told
        );
    }
}

#[test]
fn faults() {
    let mut play = Play::new();
    let fault = |play: &mut Play, on, kind, times| {
        play.command(WorldCommand::Fault(Fault { on, kind, times }))
            .unwrap();
    };
    let start = || {
        Request::Calls(CallsRequest::Start {
            number: PhoneNumber::new(WORK).unwrap(),
        })
    };
    let start_only = FaultOn::Request(RequestKind::CallStart);
    fault(&mut play, start_only, FaultKind::Fails, Some(1));
    assert_eq!(play.ask(start()), Err(Error::Failed));
    fault(
        &mut play,
        FaultOn::Device(Device::Calls),
        FaultKind::Ignored,
        None,
    );
    assert_eq!(play.try_ask(start()), None);
    assert_eq!(play.states(), []);
    // The fault on one kind goes before the one on the device.
    fault(&mut play, start_only, FaultKind::AnswerLost, None);
    assert_eq!(play.try_ask(start()), None);
    assert_eq!(play.states(), [(0, 1, Starting)]);
    play.command(WorldCommand::NoFaults).unwrap();
    play.calls(CallsRequest::HangUp { call: CallId(1) })
        .unwrap();
}

#[test]
fn texts_are_delivered_or_fail() {
    let mut play = Play::new();
    assert_eq!(
        play.send(MUM, "čau"),
        Ok(Answer::TextSent { text: TextId(1) })
    );
    assert_eq!(
        play.send("12345", "?"),
        Ok(Answer::TextSent { text: TextId(2) })
    );
    play.pass(5);
    let (one, two) = (
        TextsReport::Delivered { text: TextId(1) },
        TextsReport::Failed { text: TextId(2) },
    );
    assert_eq!(play.texts(), [(2, one), (2, two)]);
    assert_eq!(play.send(MUM, ""), Err(Error::BadText));
    assert_eq!(
        play.send(MUM, &"š".repeat(MAX_TEXT + 1)),
        Err(Error::BadText)
    );
    assert!(play.send(MUM, &"š".repeat(MAX_TEXT)).is_ok());
    play.command(WorldCommand::Network(Coverage::None)).unwrap();
    assert_eq!(play.send(MUM, "?"), Err(Error::NoNetwork));
}

#[test]
fn what_the_phone_sent_can_be_seen() {
    let mut play = Play::new();
    let seen = |play: &mut Play| match play.command(WorldCommand::Situation) {
        Ok(WorldDone::Situation(now)) => now,
        other => panic!("{other:?}"),
    };
    play.send(MUM, "čau\nmamm").unwrap();
    play.send("12345", "?").unwrap();
    let words = |now: &Situation| -> Vec<String> {
        now.texts_sent.iter().map(|text| text.to_string()).collect()
    };
    let now = seen(&mut play);
    assert_eq!(
        words(&now),
        ["to Mum, on its way: čau\nmamm", "to 12345, on its way: ?"]
    );
    assert!(
        now.to_string()
            .contains("\ntext to Mum, on its way: čau mamm\n")
    );
    play.pass(5);
    assert_eq!(
        words(&seen(&mut play)),
        ["to Mum, delivered: čau\nmamm", "to 12345, failed: ?"]
    );
    // Only the latest.
    for n in 0..MAX_SHOWN_TEXTS {
        play.send(MUM, &n.to_string()).unwrap();
    }
    let now = seen(&mut play);
    assert_eq!(now.texts_sent.len(), MAX_SHOWN_TEXTS);
    assert_eq!(now.texts_sent[0].body, "0");
}

#[test]
fn texts_may_overtake_each_other() {
    let mut play = Play::new();
    play.command(WorldCommand::Network(Coverage::Slow)).unwrap();
    play.send(MUM, "first").unwrap();
    play.pass(1);
    play.command(WorldCommand::Network(Coverage::Good)).unwrap();
    play.send(MUM, "second").unwrap();
    play.pass(20);
    let done = |id| TextsReport::Delivered { text: TextId(id) };
    assert_eq!(play.texts(), [(3, done(2)), (10, done(1))]);
}

#[test]
fn nothing_is_lost_while_out_of_reach() {
    let mut play = Play::new();
    play.send(MUM, "going into a tunnel").unwrap();
    play.command(WorldCommand::Network(Coverage::None)).unwrap();
    assert!(matches!(
        play.text_from("dad", "Kad būsi mājās?"),
        Ok(WorldDone::TextWaits { .. })
    ));
    play.pass(60);
    assert_eq!(play.texts(), []);
    play.command(WorldCommand::Network(Coverage::Good)).unwrap();
    play.pass(5);
    let texts = play.texts();
    let [
        (61, TextsReport::Received(text)),
        (61, TextsReport::Delivered { text: TextId(1) }),
    ] = &texts[..]
    else {
        panic!("{texts:?}")
    };
    assert_eq!(
        text.sent.utc_ms(),
        1_799_046_000_000,
        "the time it was written, not the time it came"
    );
}

/// What the texts say that came since the last look, and when.
fn bodies(play: &mut Play) -> Vec<(u64, String)> {
    let texts = play.texts().into_iter();
    texts
        .filter_map(|(at, text)| match text {
            TextsReport::Received(text) => Some((at, text.body)),
            _ => None,
        })
        .collect()
}

#[test]
fn texts_from_one_person_keep_their_order() {
    let network = |play: &mut Play, to| play.command(WorldCommand::Network(to)).unwrap();
    let mut play = Play::new();
    network(&mut play, Coverage::None);
    play.text_from("mum", "1").unwrap();
    network(&mut play, Coverage::Good);
    // The first one arrives a second later. The next one from mum has to wait for it, and nobody else.
    let second = play.text_from("mum", "2").unwrap();
    assert!(matches!(second, WorldDone::TextWaits { .. }), "{second:?}");
    play.text_from("anna", "3").unwrap();
    play.pass(5);
    let said = |all: &[(u64, &str)]| -> Vec<(u64, String)> {
        all.iter().map(|(at, body)| (*at, (*body).into())).collect()
    };
    assert_eq!(bodies(&mut play), said(&[(0, "3"), (1, "1"), (1, "2")]));
}

#[test]
fn what_dad_writes_after_refusing_keeps_its_place() {
    let network = |play: &mut Play, to| play.command(WorldCommand::Network(to)).unwrap();
    let mut play = Play::new();
    play.dial(DAD);
    play.pass(4);
    // He writes until second 6. An older text of his is still waiting then, as the network is back only now.
    network(&mut play, Coverage::None);
    play.text_from("dad", "older").unwrap();
    play.pass(1);
    play.command(WorldCommand::TimeBy { by: Millis(500) })
        .unwrap();
    network(&mut play, Coverage::Good);
    play.pass(5);
    let came = bodies(&mut play);
    assert_eq!(came.len(), 2);
    assert_eq!(came[0].1, "older", "{came:?}");
    assert!(came[1].1.starts_with("Nevaru"), "{came:?}");

    // What he sends while he is typing the other one is older, and comes at once.
    let now = play.world.at().whole_secs();
    play.dial(DAD);
    play.pass(5);
    let text = play.text_from("dad", "first").unwrap();
    assert!(matches!(text, WorldDone::TextArrived { .. }), "{text:?}");
    play.pass(5);
    let came = bodies(&mut play);
    assert_eq!(came[0], (now + 5, "first".into()));
    assert_eq!(came[1].0, now + 6);
}

#[test]
fn a_text_that_finds_no_place_is_logged() {
    let mut play = Play::new();
    play.dial(DAD);
    // His phone rings. The modem for texts is gone, so they pile up.
    play.command(WorldCommand::Device {
        device: Device::Texts,
        here: false,
    })
    .unwrap();
    for _ in 0..100 {
        play.text_from("mum", "x").unwrap();
    }
    assert_eq!(play.text_from("mum", "x"), Err(WorldProblem::TooManyTexts));
    play.pass(3);
    let effects = play.world.step(Event::Command {
        link: SIM,
        id: 1,
        command: WorldCommand::TimeBy {
            by: Millis::secs(1),
        },
    });
    assert!(
        effects.iter().any(
            |effect| matches!(effect, Effect::Ignored { why } if why.contains("text is lost"))
        ),
        "{effects:?}"
    );
}

#[test]
fn a_text_waits_until_the_phone_has_stored_it() {
    let mut play = Play::new();
    play.step(Event::PhoneLeft { link: PHONE });
    play.text_from("janis", "1").unwrap();
    play.text_from("anna", "2").unwrap();
    play.step(Event::PhoneCame { link: PHONE });
    play.order = Order::new();
    let waiting = |play: &mut Play| match play.ask(Request::state_of(Device::Texts)) {
        Ok(Answer::Texts(state)) => state.waiting.iter().map(|text| text.id).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(waiting(&mut play), [TextId(1), TextId(2)]);
    play.ask(Request::Texts(TextsRequest::Taken { text: TextId(1) }))
        .unwrap();
    assert_eq!(waiting(&mut play), [TextId(2)]);
    let again = play.ask(Request::Texts(TextsRequest::Taken { text: TextId(1) }));
    assert_eq!(again, Err(Error::Unknown));
}

#[test]
fn a_full_memory_makes_texts_wait() {
    let mut play = Play::new();
    for _ in 0..MAX_WAITING {
        assert!(matches!(
            play.text_from("mum", &"\u{1}".repeat(MAX_TEXT)),
            Ok(WorldDone::TextArrived { .. })
        ));
    }
    assert!(matches!(
        play.text_from("mum", "one more"),
        Ok(WorldDone::TextWaits { .. })
    ));
    // The largest answer still fits into a line.
    let state = play.ask(Request::state_of(Device::Texts));
    let answer = Answered {
        at: Millis(u64::MAX),
        result: state,
    };
    wire::encode(&wire::LineOf::<DeviceProtocol>::Answer {
        id: u64::MAX,
        body: answer,
    })
    .unwrap();
    play.texts();
    play.ask(Request::Texts(TextsRequest::Taken { text: TextId(1) }))
        .unwrap();
    play.pass(1);
    assert!(
        matches!(&play.texts()[..], [(1, TextsReport::Received(text))] if text.body == "one more")
    );
}

#[test]
fn battery_and_network_are_told() {
    let mut play = Play::new();
    play.command(WorldCommand::Battery {
        level: Percent::new(3).unwrap(),
    })
    .unwrap();
    play.command(WorldCommand::Charging { on: true }).unwrap();
    play.command(WorldCommand::Network(Coverage::None)).unwrap();
    let battery = |charging| {
        Report::Battery(Battery {
            level: Percent::new(3).unwrap(),
            charging,
        })
    };
    assert_eq!(
        play.told,
        [
            (0, battery(false)),
            (0, battery(true)),
            (0, Report::Network(Network::None))
        ]
    );
}

#[test]
fn time_stops_at_everything_that_is_due() {
    let mut play = Play::new();
    play.dial(ANNA);
    let wake = |at| Request::WakeAt { at };
    play.ask(wake(Some(Millis(2500)))).unwrap();
    let hour = Millis::secs(3600);
    let mut stops = vec![];
    while play.world.at() < hour {
        let Ok(WorldDone::Time { at, target, .. }) =
            play.command(WorldCommand::TimeTo { at: hour })
        else {
            panic!()
        };
        assert_eq!(target, hour);
        stops.push(at.0);
    }
    assert_eq!(stops, [1000, 2500, 3000, 3_600_000]);
    assert!(play.told.contains(&(2500, Report::WakeUp)));
    let back = play.command(WorldCommand::TimeTo { at: Millis(0) });
    assert_eq!(back, Err(WorldProblem::Passed { at: hour }));
}

#[test]
fn an_alarm_rings_once_and_can_be_taken_back() {
    let mut play = Play::new();
    let wake = |at| Request::WakeAt { at };
    play.ask(wake(Some(Millis(1000)))).unwrap();
    play.ask(wake(None)).unwrap();
    play.pass(5);
    assert_eq!(play.told, []);
    play.ask(wake(Some(Millis(0)))).unwrap();
    play.pass(5);
    assert_eq!(
        play.told,
        [(5000, Report::WakeUp)],
        "a moment that has passed rings at once"
    );
}

#[test]
fn a_phone_without_a_clock_can_still_give_up_waiting() {
    let mut play = Play::new();
    let wake = |at| Request::WakeAt { at };
    play.ask(wake(Some(Millis(1000)))).unwrap();
    let missing = WorldCommand::Device {
        device: Device::Time,
        here: false,
    };
    play.command(missing).unwrap();
    assert_eq!(
        play.ask(Request::state_of(Device::Time)),
        Err(Error::Missing)
    );
    play.pass(2);
    // Also an alarm that is set only now.
    play.ask(wake(Some(Millis(3000)))).unwrap();
    play.pass(2);
    assert_eq!(
        play.told,
        [
            (0, Report::Gone(Device::Time)),
            (1000, Report::WakeUp),
            (3000, Report::WakeUp)
        ]
    );
}

#[test]
fn the_two_clocks_are_separate() {
    let mut play = Play::new();
    play.pass(90);
    let set = play
        .command(WorldCommand::SetClock(SetClock::TimeOfDay {
            hour: 6,
            minute: 30,
        }))
        .unwrap();
    let WorldDone::Clock(clock) = set else {
        panic!("{set:?}")
    };
    let seven = DateTime {
        year: 2027,
        month: 1,
        day: 4,
        hour: 6,
        minute: 30,
        second: 0,
    };
    assert_eq!(clock.local(), seven);
    assert_eq!(play.told, [(90_000, Report::ClockSet(clock))]);
    play.pass(61);
    let Ok(Answer::Time(state)) = play.ask(Request::state_of(Device::Time)) else {
        panic!()
    };
    assert_eq!(
        state.clock.local(),
        DateTime {
            minute: 31,
            second: 1,
            ..seven
        }
    );
    assert_eq!(play.world.at(), Millis::secs(151));
    let wrong = play.command(WorldCommand::SetClock(SetClock::TimeOfDay {
        hour: 24,
        minute: 0,
    }));
    assert_eq!(wrong, Err(WorldProblem::NoSuchTime));
}

#[test]
fn the_real_clock_lets_each_thing_happen_at_its_moment() {
    let clock = WallTime::new(1_799_046_000_000, 120).unwrap();
    let mut world = World::new(Start {
        mode: ClockMode::Real,
        clock,
        started: 1,
    });
    world.step(Event::PhoneCame { link: PHONE });
    let request = Request::Calls(CallsRequest::Start {
        number: PhoneNumber::new(MUM).unwrap(),
    });
    world.step(Event::Asked {
        link: PHONE,
        id: 1,
        request,
    });
    assert_eq!(world.next_due(), Some(Millis(1000)));
    // The laptop was asleep for a day.
    let effects = world.step(Event::Tick {
        at: Millis::secs(86_400),
    });
    let at: Vec<u64> = effects
        .iter()
        .map(|effect| match effect {
            Effect::Report { body, .. } => body.at.whole_secs(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(at, [1, 8, 38]);
    assert_eq!(world.at(), Millis::secs(86_400));
    world.step(Event::Tick { at: Millis(5) });
    assert_eq!(world.at(), Millis::secs(86_400), "time never goes back");
    let by = WorldCommand::TimeBy { by: Millis(1) };
    let effects = world.step(Event::Command {
        link: SIM,
        id: 1,
        command: by,
    });
    assert!(matches!(
        effects[..],
        [Effect::Reply {
            body: Err(WorldProblem::ClockIsReal),
            ..
        }]
    ));
}

#[test]
fn people_are_found_by_name_and_number() {
    let mut play = Play::new();
    for name in ["jānis", "Janis", "JĀNIS", JANIS] {
        let call = play.command(WorldCommand::CallFrom {
            who: Who::from_word(name),
        });
        assert!(
            matches!(&call, Ok(WorldDone::Calling { from, .. }) if from == "Jānis"),
            "{call:?}"
        );
        play.other_side(OtherSide::HangsUp).unwrap();
    }
    let bob = play.command(WorldCommand::CallFrom {
        who: Who::from_word("bob"),
    });
    assert!(matches!(bob, Err(WorldProblem::NobodyCalled { people, .. }) if people.len() == 6));
    assert_eq!(play.text_from("hidden", "x"), Err(WorldProblem::HiddenText));
}

#[test]
fn the_phone_can_read_the_people_as_contacts() {
    let json = serde_json::to_string(&world::people()).unwrap();
    let contacts: Vec<phone_api::Contact> = serde_json::from_str(&json).unwrap();
    assert_eq!(contacts.len(), 6);
    assert_eq!(contacts[1].name, "Mum");
}

#[test]
fn a_watcher_is_told_what_was_done_and_what_changed() {
    const OTHER: u64 = 3;
    let mut world = Play::new().world;
    let mut shown = |link, command: &WorldCommand| {
        let effects = world.step(Event::Command {
            link,
            id: 1,
            command: command.clone(),
        });
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Show { link, body } => Some((link, body)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let charging = |on| WorldCommand::Charging { on };
    assert_eq!(shown(SIM, &charging(true)), []);
    assert_eq!(shown(SIM, &WorldCommand::Watch), [], "from now on");
    let changed = shown(OTHER, &charging(false));
    let battery = Battery {
        level: Percent::new(80).unwrap(),
        charging: false,
    };
    let did = (
        SIM,
        WorldReport::Did {
            at: Millis(0),
            command: charging(false),
            done: WorldDone::Battery(battery),
        },
    );
    assert_eq!(changed[0], did);
    assert!(
        matches!(&changed[1..], [(SIM, WorldReport::Situation(now))] if now.battery == battery),
        "{changed:?}"
    );
    // Done, but nothing is different now.
    assert_eq!(shown(OTHER, &charging(false)), [did]);
    // These do nothing.
    for nothing in [
        WorldCommand::Situation,
        WorldCommand::OtherSide {
            who: None,
            does: OtherSide::HangsUp,
        },
    ] {
        assert_eq!(shown(OTHER, &nothing), []);
    }
}

#[test]
fn what_was_recorded_plays_the_same_again() {
    let who = |name| Who::from_word(name);
    let mut first = Play::new();
    first.command(WorldCommand::Watch).unwrap();
    let mut recorded = vec![];
    let mut next = vec![
        WorldCommand::CallFrom { who: who("mum") },
        WorldCommand::TextFrom {
            who: who("dad"),
            body: "Kad būsi mājās?".into(),
        },
        WorldCommand::CallFrom { who: who("nobody") },
        WorldCommand::TimeBy {
            by: Millis::secs(50),
        },
        WorldCommand::Situation,
        WorldCommand::Network(Coverage::Slow),
    ]
    .into_iter();
    let mut rest = None;
    while let Some(command) = rest.take().or_else(|| next.next()) {
        for effect in first.world.step(Event::Command {
            link: 7,
            id: 1,
            command,
        }) {
            let Effect::Show { body, .. } = effect else {
                continue;
            };
            // Through the line, as `sim record` gets it.
            let line = wire::encode(&body).unwrap();
            if let WorldReport::Did { command, done, .. } = wire::decode(&line).unwrap() {
                if let WorldDone::Time { at, target, .. } = done
                    && at < target
                {
                    rest = Some(WorldCommand::TimeTo { at: target });
                }
                recorded.push(command);
            }
        }
    }
    assert_eq!(
        recorded.len(),
        5,
        "the call ends at 45 s, so time takes two"
    );
    let mut second = Play::new();
    for command in recorded {
        second.command(command).unwrap();
    }
    let situation = |play: &mut Play| play.command(WorldCommand::Situation);
    assert_eq!(situation(&mut first), situation(&mut second));
}

#[test]
fn skipped_time_with_both_clocks() {
    for mode in [ClockMode::Manual, ClockMode::Real] {
        let clock = WallTime::new(1_799_046_000_000, 120).unwrap();
        let mut world = World::new(Start {
            mode,
            clock,
            started: 1,
        });
        world.step(Event::PhoneCame { link: PHONE });
        let skip = |world: &mut World, by| {
            let command = WorldCommand::TimeSkip { by };
            let (link, id) = (SIM, 1);
            world.step(Event::Command { link, id, command })
        };
        world.step(Event::Command {
            link: SIM,
            id: 1,
            command: WorldCommand::CallFrom {
                who: Who::from_word("mum"),
            },
        });
        let effects = skip(&mut world, Millis::secs(60));
        // She has given up after 45 seconds, and the phone is told so.
        let Effect::Report { body, .. } = &effects[0] else {
            panic!("{effects:?}");
        };
        assert_eq!(body.at, Millis::secs(45));
        let Some(Effect::Reply { body: Ok(done), .. }) = effects.last() else {
            panic!("{effects:?}");
        };
        let at = Millis::secs(60);
        let clock = clock.plus(at);
        let target = at;
        assert_eq!(*done, WorldDone::Time { at, target, clock });
        assert!(matches!(
            skip(&mut world, Millis(u64::MAX))[..],
            [Effect::Reply {
                body: Err(WorldProblem::NoSuchTime),
                ..
            }]
        ));
        if mode == ClockMode::Real {
            // The laptop's clock goes on from there, and knows nothing of it.
            let request = Request::WakeAt {
                at: Some(Millis::secs(70)),
            };
            let (link, id) = (PHONE, 2);
            world.step(Event::Asked { link, id, request });
            assert_eq!(world.next_due(), Some(Millis::secs(10)));
            let effects = world.step(Event::Tick {
                at: Millis::secs(10),
            });
            assert_eq!(effects.len(), 1);
            assert_eq!(world.at(), Millis::secs(70));
        }
    }
}

/// The shell waits by a clock that stands still while the laptop sleeps. So it must never wait long, or the phone's clock would stay behind.
#[test]
fn after_the_laptop_slept_the_time_is_right_again_soon() {
    let clock = WallTime::new(1_799_046_000_000, 120).unwrap();
    let new = |mode| {
        World::new(Start {
            mode,
            clock,
            started: 1,
        })
    };
    assert_eq!(new(ClockMode::Manual).next_tick(), None);

    let mut world = new(ClockMode::Real);
    let command = |command| Event::Command {
        link: SIM,
        id: 1,
        command,
    };
    world.step(Event::PhoneCame { link: PHONE });
    world.step(command(WorldCommand::Watch));
    assert_eq!(world.next_tick(), Some(Millis::secs(1)), "nothing is due");
    // Somebody in a hurry changes nothing about that.
    let by = Millis::secs(600);
    world.step(command(WorldCommand::TimeSkip { by }));
    assert_eq!(world.next_tick(), Some(Millis::secs(1)));
    let who = Who::from_word("mum");
    world.step(command(WorldCommand::CallFrom { who }));
    // Time alone isn't told each second, or the controls would be drawn for nothing.
    let at = world.next_tick().unwrap();
    assert_eq!(world.step(Event::Tick { at }), []);
    assert_eq!(world.next_tick(), Some(Millis::secs(2)));

    // The laptop sleeps for an hour. She has given up long ago, and everybody hears what time it is.
    let at = Millis::secs(3601);
    let effects = world.step(Event::Tick { at });
    let [
        Effect::Report { body: ended, .. },
        Effect::Show {
            body: WorldReport::Situation(now),
            ..
        },
    ] = &effects[..]
    else {
        panic!("{effects:?}");
    };
    assert_eq!(ended.at, Millis::secs(645));
    assert_eq!(now.at, Millis::secs(4201));
    assert_eq!(now.clock, clock.plus(Millis::secs(4201)));
    assert_eq!(world.next_tick(), Some(Millis::secs(3602)));
    // Another minute begins, and that is told.
    let at = Millis::secs(3659);
    assert!(matches!(world.step(Event::Tick { at })[..], []));
    let at = Millis::secs(3660);
    let effects = world.step(Event::Tick { at });
    assert!(matches!(effects[..], [Effect::Show { .. }]), "{effects:?}");
}
