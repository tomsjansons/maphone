//! The order of messages, and how they look.
use device_api::*;

fn number() -> Option<PhoneNumber> {
    Some(PhoneNumber::new("+99900000001").unwrap())
}

fn call(id: u64, direction: Direction, state: CallState) -> Call {
    Call {
        id: CallId(id),
        direction,
        number: number(),
        state,
    }
}

fn report(at: u64, report: Report) -> Reported {
    Reported {
        at: Millis(at),
        report,
    }
}

/// An `Order` that knows that there are no calls.
fn no_calls() -> Order {
    let mut order = Order::new();
    order.asked(1, &Request::state_of(Device::Calls)).unwrap();
    order
        .answered(1, &ok(0, Answer::Calls(CallsState::default())))
        .unwrap();
    order
}

fn ok(at: u64, answer: Answer) -> Answered {
    Answered {
        at: Millis(at),
        result: Ok(answer),
    }
}

const SINCE: Millis = Millis(0);
const STATES: [CallState; 5] = [
    CallState::Starting,
    CallState::RingingThere,
    CallState::RingingHere,
    CallState::Active { since: SINCE },
    CallState::OnHold { since: SINCE },
];

#[test]
fn only_the_drawn_paths_are_allowed() {
    use CallState::*;
    let drawn = [
        (Starting, RingingThere),
        (RingingThere, Active { since: SINCE }),
        (RingingHere, Active { since: SINCE }),
        (Active { since: SINCE }, OnHold { since: SINCE }),
        (OnHold { since: SINCE }, Active { since: SINCE }),
    ];
    for from in STATES {
        for to in STATES {
            assert_eq!(
                from.may_become(to),
                drawn.contains(&(from, to)),
                "{from:?} to {to:?}"
            );
        }
        assert!(from.may_become(Ended {
            reason: EndReason::HungUpHere
        }));
        assert!(
            !Ended {
                reason: EndReason::Failed
            }
            .may_become(from)
        );
    }
    assert!(!Active { since: SINCE }.may_become(OnHold { since: Millis(1) }));
}

#[test]
fn every_reason_has_its_states() {
    use EndReason::*;
    for reason in EndReason::ALL {
        let (out, here, answered) = match reason {
            HungUpHere | Failed => (true, true, true),
            HungUpThere | LineLost => (false, true, true),
            Busy | NoAnswer | Refused | NoNetwork => (true, false, false),
        };
        let expected = [out, out, here, answered, answered];
        assert_eq!(
            STATES.map(|state| state.may_end_by(reason)),
            expected,
            "{reason:?}"
        );
    }
}

#[test]
fn a_whole_call_passes() {
    let mut order = no_calls();
    for (at, state) in [
        (0, CallState::Starting),
        (1000, CallState::RingingThere),
        (
            3000,
            CallState::Active {
                since: Millis(3000),
            },
        ),
        (
            4000,
            CallState::OnHold {
                since: Millis(3000),
            },
        ),
        (
            5000,
            CallState::Active {
                since: Millis(3000),
            },
        ),
        (
            6000,
            CallState::Ended {
                reason: EndReason::HungUpThere,
            },
        ),
    ] {
        order
            .reported(&report(at, Report::Call(call(1, Direction::Out, state))))
            .unwrap();
    }
    assert_eq!(order.calls(), []);
    let again = report(
        6000,
        Report::Call(call(1, Direction::Out, CallState::Starting)),
    );
    assert!(order.reported(&again).is_err(), "a number is used once");
}

#[test]
fn two_active_calls_are_refused() {
    let mut order = no_calls();
    let active = CallState::Active { since: Millis(0) };
    let mut tell =
        |id, state| order.reported(&report(0, Report::Call(call(id, Direction::In, state))));
    tell(1, CallState::RingingHere).unwrap();
    tell(1, active).unwrap();
    tell(2, CallState::RingingHere).unwrap();
    assert!(tell(2, active).is_err());
}

#[test]
fn a_call_that_went_on_is_found_after_connecting() {
    let mut order = Order::new();
    let goes_on = call(7, Direction::In, CallState::Active { since: Millis(10) });
    order.asked(1, &Request::state_of(Device::Calls)).unwrap();
    order
        .answered(
            1,
            &ok(
                50,
                Answer::Calls(CallsState {
                    calls: vec![goes_on.clone()],
                }),
            ),
        )
        .unwrap();
    assert_eq!(order.calls(), [goes_on]);
    // From now on it is known what there is, so nothing can appear in the middle.
    let sudden = call(8, Direction::In, CallState::OnHold { since: Millis(10) });
    assert!(order.reported(&report(50, Report::Call(sudden))).is_err());
}

#[test]
fn the_whole_state_must_agree() {
    let mut order = no_calls();
    order
        .reported(&report(
            5,
            Report::Call(call(1, Direction::In, CallState::RingingHere)),
        ))
        .unwrap();
    order.asked(2, &Request::state_of(Device::Calls)).unwrap();
    assert!(
        order
            .answered(2, &ok(5, Answer::Calls(CallsState::default())))
            .is_err()
    );
}

#[test]
fn answers_come_once_and_fit() {
    let mut order = Order::new();
    let battery = Answer::Battery(Battery {
        level: Percent::FULL,
        charging: false,
    });
    assert!(
        order.answered(1, &ok(0, battery.clone())).is_err(),
        "nothing was asked"
    );
    order.asked(1, &Request::state_of(Device::Battery)).unwrap();
    assert!(
        order.asked(1, &Request::state_of(Device::Battery)).is_err(),
        "the number is used"
    );
    order.answered(1, &ok(0, battery.clone())).unwrap();
    assert!(order.answered(1, &ok(0, battery.clone())).is_err(), "twice");
    order.asked(2, &Request::state_of(Device::Network)).unwrap();
    assert!(
        order.answered(2, &ok(0, battery)).is_err(),
        "not what was asked"
    );
}

#[test]
fn time_never_goes_back() {
    let mut order = Order::new();
    order
        .reported(&report(5, Report::Network(Network::None)))
        .unwrap();
    assert!(
        order
            .reported(&report(4, Report::Network(Network::None)))
            .is_err()
    );
}

#[test]
fn devices_come_and_go_in_turns() {
    let mut order = no_calls();
    let ringing = Report::Call(call(1, Direction::In, CallState::RingingHere));
    order.reported(&report(0, ringing.clone())).unwrap();
    assert!(
        order
            .clone()
            .reported(&report(0, Report::Gone(Device::Calls)))
            .is_err(),
        "a call is left"
    );
    let lost = CallState::Ended {
        reason: EndReason::LineLost,
    };
    order
        .reported(&report(0, Report::Call(call(1, Direction::In, lost))))
        .unwrap();
    order
        .reported(&report(0, Report::Gone(Device::Calls)))
        .unwrap();
    assert!(
        order.clone().reported(&report(0, ringing)).is_err(),
        "nobody is there to tell it"
    );
    order
        .reported(&report(0, Report::Here(Device::Calls)))
        .unwrap();
    assert!(
        order
            .reported(&report(0, Report::Here(Device::Calls)))
            .is_err()
    );
}

#[test]
fn texts_end_once() {
    let mut order = Order::new();
    let (delivered, failed) = (
        TextsReport::Delivered { text: TextId(1) },
        TextsReport::Failed { text: TextId(1) },
    );
    order
        .reported(&report(0, Report::Texts(delivered)))
        .unwrap();
    assert!(order.reported(&report(0, Report::Texts(failed))).is_err());
}

#[test]
fn nobody_is_woken_too_early() {
    let mut order = Order::new();
    let wake = |at| Request::WakeAt { at };
    assert!(order.clone().reported(&report(0, Report::WakeUp)).is_err());
    order.asked(1, &wake(Some(Millis(100)))).unwrap();
    assert!(order.clone().reported(&report(99, Report::WakeUp)).is_err());
    // The answer may be lost, the alarm rings all the same.
    order
        .clone()
        .reported(&report(100, Report::WakeUp))
        .unwrap();
    order.asked(2, &wake(None)).unwrap();
    order.answered(2, &ok(0, Answer::Done)).unwrap();
    assert!(order.reported(&report(100, Report::WakeUp)).is_err());
}

#[test]
fn an_alarm_on_its_way_rings_after_the_one_before() {
    let mut order = Order::new();
    let wake = |at| Request::WakeAt {
        at: Some(Millis(at)),
    };
    order.asked(1, &wake(100)).unwrap();
    order.answered(1, &ok(0, Answer::Done)).unwrap();
    order.asked(2, &wake(50)).unwrap();
    // The device gets the second only after the first has rung.
    order.reported(&report(100, Report::WakeUp)).unwrap();
    order.answered(2, &ok(100, Answer::Done)).unwrap();
    order.reported(&report(100, Report::WakeUp)).unwrap();
    assert!(order.reported(&report(100, Report::WakeUp)).is_err());
}

#[test]
fn the_alarm_is_never_missing() {
    let mut order = Order::new();
    let wake = Request::WakeAt {
        at: Some(Millis(100)),
    };
    order.asked(1, &wake).unwrap();
    let missing = Answered {
        at: Millis(0),
        result: Err(Error::Missing),
    };
    assert!(order.clone().answered(1, &missing).is_err());
    order.answered(1, &ok(0, Answer::Done)).unwrap();
    // The time of day may go, and the alarm rings all the same.
    order
        .reported(&report(50, Report::Gone(Device::Time)))
        .unwrap();
    order.reported(&report(100, Report::WakeUp)).unwrap();
}

#[test]
fn messages_look_as_documented() {
    let start = Request::Calls(CallsRequest::Start {
        number: PhoneNumber::new("112").unwrap(),
    });
    assert_eq!(
        serde_json::to_string(&start).unwrap(),
        r#"{"calls":{"start":{"number":"112"}}}"#
    );
    let on = Report::Network(Network::On {
        kind: NetworkKind::G4,
        strength: Percent::FULL,
    });
    let json = serde_json::to_string(&report(5, on)).unwrap();
    assert_eq!(
        json,
        r#"{"at":5,"report":{"network":{"on":{"kind":"4g","strength":100}}}}"#
    );
    let gone = Answered {
        at: Millis(1),
        result: Err(Error::Missing),
    };
    assert_eq!(
        serde_json::to_string(&gone).unwrap(),
        r#"{"at":1,"result":{"Err":"missing"}}"#
    );
    for kind in RequestKind::ALL {
        assert!(serde_json::to_string(&kind).is_ok());
    }
}

#[test]
fn wrong_values_can_not_be_read() {
    fn reads<T: serde::de::DeserializeOwned>(json: &str) -> bool {
        serde_json::from_str::<T>(json).is_ok()
    }
    assert!(reads::<Percent>("100") && !reads::<Percent>("101") && !reads::<Percent>("-1"));
    assert!(reads::<PhoneNumber>("\"+1*#\""));
    for bad in ["\"\"", "\"+\"", "\"1+\"", "\"mum\"", "\"1 2\""] {
        assert!(!reads::<PhoneNumber>(bad), "{bad}");
    }
    assert!(
        PhoneNumber::new(&"1".repeat(80)).is_ok() && PhoneNumber::new(&"1".repeat(81)).is_err()
    );
    assert!(reads::<Tone>("\"#\"") && !reads::<Tone>("\"E\""));
    assert!(!reads::<WallTime>(r#"{"utc_ms":0,"offset_minutes":0}"#));
    assert!(!reads::<WallTime>(
        r#"{"utc_ms":1800000000000,"offset_minutes":900}"#
    ));
}

#[test]
fn dates() {
    let date = |year, month, day| DateTime {
        year,
        month,
        day,
        hour: 9,
        minute: 30,
        second: 1,
    };
    let time = WallTime::from_local(date(2027, 1, 2), 120).unwrap();
    assert_eq!(time.utc_ms(), 1_798_875_001_000);
    assert_eq!(time.local(), date(2027, 1, 2));
    assert_eq!(date(2027, 1, 2).weekday(), Some(6));
    assert_eq!(date(2028, 2, 29).weekday(), Some(2));
    assert!(WallTime::from_local(date(2027, 2, 29), 0).is_err());
    assert!(WallTime::from_local(date(2027, 13, 1), 0).is_err());
    assert!(WallTime::from_local(date(0, 0, 0), 0).is_err());
    assert_eq!(time.plus(Millis(u64::MAX)).local().year, 9999);
}

#[test]
fn fuzz_some() {
    wire::chance::seeded(20_000, 400, device_api::fuzz);
}
