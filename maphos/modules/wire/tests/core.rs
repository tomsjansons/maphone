//! The core: lines, messages, quiet.
use wire::*;

type Any = Line<u8, String, bool>;

#[test]
fn a_message_looks_as_expected() {
    let line = encode(&Any::Request { id: 7, body: 3 }).unwrap();
    assert_eq!(line, b"{\"request\":{\"id\":7,\"body\":3}}\n");
    assert_eq!(decode::<Any>(&line), Ok(Any::Request { id: 7, body: 3 }));
    assert_eq!(decode::<Any>(b"\"ask_counts\""), Ok(Any::AskCounts));
}

#[test]
fn a_line_break_in_a_text_stays_inside_the_line() {
    let line = encode(&Any::Answer {
        id: 1,
        body: "a\nb".into(),
    })
    .unwrap();
    assert_eq!(Lines::new().push(&line).len(), 1);
}

#[test]
fn nonsense_is_an_error() {
    for bad in [
        &b""[..],
        b"{",
        b"{}",
        b"\xff",
        b"{\"request\":{\"id\":-1,\"body\":3}}",
        b"[[[[[[",
    ] {
        assert!(
            matches!(decode::<Any>(bad), Err(Unreadable::NotAMessage(_))),
            "{bad:?}"
        );
    }
    let deep = vec![b'['; 100_000];
    assert!(decode::<serde_json::Value>(&deep).is_err());
}

#[test]
fn the_number_of_a_request_survives_a_bad_body() {
    assert_eq!(
        id_of(b"{\"request\":{\"id\":9,\"body\":{\"no\":[1]}}}"),
        Some(9)
    );
    assert_eq!(id_of(b"{\"report\":{\"body\":true}}"), None);
}

#[test]
fn the_limit_is_exact() {
    let text = "x".repeat(MAX_LINE - 2);
    let line = encode(&text).unwrap();
    assert_eq!(line.len(), MAX_LINE + 1);
    assert_eq!(decode::<String>(&line), Ok(text));
    assert_eq!(encode(&"x".repeat(MAX_LINE - 1)), Err(Unreadable::TooLong));

    let mut lines = Lines::new();
    assert_eq!(lines.push(&vec![b'x'; MAX_LINE]), vec![]);
    assert_eq!(lines.push(b"\n").pop(), Some(Ok(vec![b'x'; MAX_LINE])));
    lines.push(&vec![b'x'; MAX_LINE + 1]);
    lines.push(&vec![b'x'; MAX_LINE]);
    assert_eq!(
        lines.push(b"\n1\n"),
        vec![Err(Unreadable::TooLong), Ok(b"1".to_vec())]
    );
}

fn counts(program: &str, with: &str, sent: u64, handled: u64) -> Counts {
    let links = vec![LinkCounts {
        link: "1".into(),
        with: with.into(),
        sent,
        handled,
    }];
    Counts {
        program: program.into(),
        links,
        missing: vec![],
    }
}

fn alone(program: &str, missing: &[&str]) -> Counts {
    Counts {
        program: program.into(),
        links: vec![],
        missing: missing.iter().map(|name| (*name).into()).collect(),
    }
}

fn phone() -> Running {
    Running::new("phone", &["phone"])
}

/// The phone calls it `device`, and never `world`.
fn world() -> Running {
    Running::new("world", &["device", "world"])
}

#[test]
fn quiet_needs_two_equal_rounds_with_everything_handled() {
    let running = [phone(), world()];
    let now = [
        counts("phone", "device", 2, 5),
        counts("world", "phone", 5, 2),
    ];
    assert_eq!(quiet(&running, &now, &now), vec![]);
    let early = [
        counts("phone", "device", 2, 4),
        counts("world", "phone", 5, 2),
    ];
    assert_eq!(quiet(&running, &early, &now)[0].why, WhyBusy::Moving);
    let busy = quiet(&running, &early, &early);
    assert_eq!(busy.len(), 1);
    assert_eq!(
        busy[0].to_string(),
        "phone has handled 4 of 5 messages from device"
    );
}

#[test]
fn a_missing_connection_is_not_quiet() {
    let why = |round: &[Counts]| quiet(&[phone(), world()], round, round)[0].why.clone();
    let half = [counts("phone", "device", 0, 0), alone("world", &[])];
    assert_eq!(why(&half), WhyBusy::HalfConnected("device".into()));
    let half = [alone("phone", &[]), counts("world", "phone", 0, 0)];
    assert_eq!(why(&half), WhyBusy::HalfConnected("phone".into()));
    let lost = [alone("phone", &["device"]), alone("world", &[])];
    assert_eq!(why(&lost), WhyBusy::NotConnected("device".into()));
    assert_eq!(why(&[alone("world", &[])]), WhyBusy::Silent);
}

#[test]
fn a_program_that_should_not_run_does_not_matter() {
    for left in [
        alone("phone", &["device"]),
        // The phone hasn't noticed yet, and has sent something that nobody will handle.
        counts("phone", "device", 3, 0),
    ] {
        let round = [left];
        assert_eq!(quiet(&[phone()], &round, &round), vec![]);
        // It should run, but doesn't.
        let busy = quiet(&[phone(), world()], &round, &round);
        assert!(
            busy.iter()
                .any(|busy| busy.program == "world" && busy.why == WhyBusy::Silent)
        );
    }
}

#[test]
fn fuzz_some() {
    // Random bytes are rarely a message, so some good ones are damaged as well.
    let good = br#"{"hello":{"program":"phone","link":"phone-1","counted":true}}"#;
    chance::seeded(20_000, 200, |data| {
        wire::fuzz(data);
        let mut line = vec![0];
        line.extend_from_slice(good);
        for change in data.as_chunks::<2>().0.iter().take(3) {
            let at = 1 + usize::from(change[0]) % good.len();
            line[at] = change[1];
        }
        wire::fuzz(&line);
    });
}
