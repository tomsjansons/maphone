//! How the messages look, and that the largest snapshot fits into a line.
use device_api::*;
use phone_api::*;

#[test]
fn asking_looks_as_documented() {
    let ask = Ask::Dial {
        number: PhoneNumber::new("112").unwrap(),
    };
    assert_eq!(
        serde_json::to_string(&ask).unwrap(),
        r#"{"dial":{"number":"112"}}"#
    );
    assert_eq!(
        serde_json::to_string(&Ask::TurnOff).unwrap(),
        r#""turn_off""#
    );
}

#[test]
fn the_largest_snapshot_fits_into_a_line() {
    let number = PhoneNumber::new(&"1".repeat(80)).unwrap();
    // Every character of a text may need six bytes, as \u0001 does.
    let message = Message {
        id: MessageId(u64::MAX),
        body: "\u{1}".repeat(MAX_TEXT),
        time: None,
        state: MessageState::Received,
    };
    let thread = |messages| Thread {
        with: Sender::Number(number.clone()),
        name: Some("š".repeat(40)),
        unread: u32::MAX,
        messages,
        has_more: true,
    };
    let mut snapshot = Snapshot::starting();
    snapshot.threads = vec![thread(vec![]); MAX_THREADS];
    snapshot.threads[0] = thread(vec![message; MAX_MESSAGES]);
    snapshot.contacts = vec![
        Contact {
            name: "š".repeat(10),
            number: number.clone()
        };
        200
    ];
    let line = wire::encode(&wire::LineOf::<PhoneProtocol>::Report {
        body: snapshot.clone(),
    })
    .unwrap();
    let back: wire::LineOf<PhoneProtocol> = wire::decode(&line).unwrap();
    assert_eq!(back, wire::Line::Report { body: snapshot });
}

#[test]
fn missed_calls() {
    let who = Who {
        name: None,
        number: None,
    };
    let missed = EndedCall {
        id: CallId(1),
        who: who.clone(),
        direction: Direction::In,
        reason: Some(EndReason::HungUpThere),
        seconds: None,
    };
    assert!(missed.is_missed());
    assert!(
        !EndedCall {
            reason: Some(EndReason::HungUpHere),
            ..missed.clone()
        }
        .is_missed()
    );
    assert!(
        !EndedCall {
            seconds: Some(0),
            ..missed.clone()
        }
        .is_missed()
    );
    assert!(
        !EndedCall {
            direction: Direction::Out,
            ..missed
        }
        .is_missed()
    );
    assert_eq!(who.to_string(), "Hidden number");
}

#[test]
fn devices_are_found_by_name() {
    let mut devices = Devices::all(Presence::Here);
    for device in Device::ALL {
        devices.set(device, Presence::Gone);
        assert_eq!(devices.get(device), Presence::Gone);
    }
    assert_eq!(devices, Devices::all(Presence::Gone));
}
