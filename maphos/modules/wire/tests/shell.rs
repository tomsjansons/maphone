//! The sockets, with several programs inside one test. Nothing here waits for a length of time: each step waits for
//! something to happen, with a limit that only a failure reaches.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use wire::shell::{CallError, Caller, Event, Hub, Instance, Log, NotSent, Port, Quiet, What};
use wire::{Busy, LogLine, Message, MessageOf, Protocol, Running, Unreadable, WhyBusy};

struct Talk;
impl Protocol for Talk {
    type Request = u32;
    type Answer = String;
    type Report = Vec<u8>;
}
type Msg = MessageOf<Talk>;

const LIMIT: Duration = Duration::from_secs(10);

struct Folder(PathBuf);
impl Folder {
    fn new(more: &str) -> (Self, Instance) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let top = std::env::temp_dir().join(format!("wire-{}-{n}", std::process::id()));
        let instance = Instance::open(top.join(more)).unwrap();
        (Self(top), instance)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn next(hub: &mut Hub<Msg>) -> Event<Msg> {
    hub.next(Some(LIMIT)).expect("an event")
}

fn listening(at: &Instance) -> (Hub<Msg>, Port<Talk>) {
    let mut hub = Hub::new("server");
    let port = hub.listen::<Talk>(&at.socket("talk"), |m| m).unwrap();
    (hub, port)
}

fn connecting(at: &Instance) -> (Hub<Msg>, Port<Talk>) {
    let mut hub = Hub::new("client");
    let port = hub
        .connect::<Talk>("talk", &at.socket("talk"), |m| m)
        .unwrap();
    (hub, port)
}

fn is_opened(event: &Event<Msg>) -> bool {
    matches!(event.what, What::Opened { .. })
}

#[test]
fn a_request_gets_its_answer() {
    let (_folder, at) = Folder::new("a");
    let (mut client, c) = connecting(&at);
    // The client was there first, and tries until the server is there.
    let (mut server, s) = listening(&at);
    let there = next(&mut client);
    assert_eq!(
        there.what,
        What::Opened {
            with: "talk".into(),
            counted: true
        }
    );
    let here = next(&mut server);
    assert_eq!(
        here.what,
        What::Opened {
            with: "client".into(),
            counted: true
        }
    );
    assert!(s.is(&here) && c.is(&there));

    let id = client.request(c, there.link, 5).unwrap();
    assert_eq!(
        next(&mut server).what,
        What::Message(Message::Request { id, body: 5 })
    );
    server.answer(s, here.link, id, "five".into()).unwrap();
    server.report(s, here.link, vec![1]).unwrap();
    assert_eq!(
        next(&mut client).what,
        What::Message(Message::Answer {
            id,
            body: "five".into()
        })
    );
    assert_eq!(
        next(&mut client).what,
        What::Message(Message::Report { body: vec![1] })
    );
    assert_eq!(client.next(Some(Duration::ZERO)), None);
}

#[test]
fn a_client_comes_back_after_a_restart() {
    let (_folder, at) = Folder::new("a");
    let (mut client, c) = connecting(&at);
    let asking = std::thread::spawn(move || {
        let mut closed = None;
        while let Some(event) = client.next(None) {
            match event.what {
                What::Opened { .. } => {
                    _ = client.request(c, event.link, 1);
                    if let Some(old) = closed {
                        assert_eq!(client.request(c, old, 2), Err(NotSent::Gone));
                    }
                }
                What::Closed => closed = Some(event.link),
                _ => return,
            }
        }
    });
    for last in [false, false, true] {
        // The socket file of the last round is still there.
        let (mut server, s) = listening(&at);
        assert!(is_opened(&next(&mut server)));
        let asked = next(&mut server);
        assert!(matches!(
            asked.what,
            What::Message(Message::Request { body: 1, .. })
        ));
        if last {
            server.answer(s, asked.link, 1, String::new()).unwrap();
            asking.join().unwrap();
            return;
        }
    }
}

#[test]
fn a_socket_in_use_is_not_taken_away() {
    let (_folder, at) = Folder::new("a");
    let (_server, _) = listening(&at);
    let mut second = Hub::<Msg>::new("server");
    assert!(second.listen::<Talk>(&at.socket("talk"), |m| m).is_err());
    std::fs::write(at.socket("file"), "not a socket").unwrap();
    assert!(second.listen::<Talk>(&at.socket("file"), |m| m).is_err());
    assert!(at.socket("file").exists());
}

#[test]
fn a_long_path_works() {
    let (_folder, at) = Folder::new(&"long/".repeat(40));
    let (mut server, _) = listening(&at);
    let (mut client, _) = connecting(&at);
    assert!(is_opened(&next(&mut server)) && is_opened(&next(&mut client)));
}

#[test]
fn a_bad_line_is_answered_and_ends_nothing() {
    let (_folder, at) = Folder::new("a");
    let (mut server, s) = listening(&at);
    let mut raw = UnixStream::connect(at.socket("talk")).unwrap();
    raw.set_read_timeout(Some(LIMIT)).unwrap();
    raw.write_all(
        b"what?\n{\"request\":{\"id\":4,\"body\":\"x\"}}\n{\"request\":{\"id\":5,\"body\":6}}\n",
    )
    .unwrap();
    assert!(matches!(
        next(&mut server).what,
        What::Opened { counted: false, .. }
    ));
    assert!(matches!(next(&mut server).what, What::Unreadable(_)));
    assert!(matches!(next(&mut server).what, What::Unreadable(_)));
    let good = next(&mut server);
    assert_eq!(
        good.what,
        What::Message(Message::Request { id: 5, body: 6 })
    );
    server.answer(s, good.link, 5, "ok".into()).unwrap();
    let lines: Vec<String> = BufReader::new(raw)
        .lines()
        .take(3)
        .map(Result::unwrap)
        .collect();
    assert!(
        lines[0].starts_with("{\"error\":{\"id\":null"),
        "{}",
        lines[0]
    );
    assert!(lines[1].starts_with("{\"error\":{\"id\":4"), "{}", lines[1]);
    assert_eq!(lines[2], "{\"answer\":{\"id\":5,\"body\":\"ok\"}}");
}

#[test]
fn a_line_without_end_is_an_error_and_not_kept() {
    let (_folder, at) = Folder::new("a");
    let (mut server, _) = listening(&at);
    let mut raw = UnixStream::connect(at.socket("talk")).unwrap();
    for _ in 0..3 {
        raw.write_all(&vec![b'x'; wire::MAX_LINE]).unwrap();
    }
    raw.write_all(b"\n").unwrap();
    assert!(is_opened(&next(&mut server)));
    assert_eq!(
        next(&mut server).what,
        What::Unreadable(Unreadable::TooLong)
    );
}

#[test]
fn an_answer_that_is_too_long_becomes_an_error() {
    let (_folder, at) = Folder::new("a");
    let (mut server, s) = listening(&at);
    let (mut client, c) = connecting(&at);
    let link = next(&mut client).link;
    let id = client.request(c, link, 1).unwrap();
    let here = next(&mut server).link;
    next(&mut server);
    let sent = server.answer(s, here, id, "x".repeat(wire::MAX_LINE));
    assert_eq!(sent, Err(NotSent::Unwritable(Unreadable::TooLong)));
    assert_eq!(
        next(&mut client).what,
        What::Refused {
            id: Some(id),
            error: Unreadable::TooLong
        }
    );
}

#[test]
fn a_peer_that_never_reads_blocks_nobody() {
    let (_folder, at) = Folder::new("a");
    let (mut server, s) = listening(&at);
    let mut deaf = UnixStream::connect(at.socket("talk")).unwrap();
    deaf.write_all(b"{\"hello\":{\"program\":\"deaf\",\"link\":\"d\",\"counted\":true}}\n")
        .unwrap();
    let link = next(&mut server).link;
    let big = vec![100u8; 250_000];
    let refused = (0..1000).find_map(|_| server.report(s, link, big.clone()).err());
    assert_eq!(refused, Some(NotSent::TooSlow));
    assert_eq!(next(&mut server).what, What::Closed);
    let _ = deaf.read(&mut [0]);
}

#[test]
fn quiet_waits_until_everything_is_handled() {
    let (_folder, at) = Folder::new("a");
    let here = |name, socket: &str| (Running::new(name, &[socket]), at.socket(socket));

    // Without the server the client isn't quiet.
    let (mut client, c) = connecting(&at);
    client.listen::<Talk>(&at.socket("own"), |m| m).unwrap();
    let answering = std::thread::spawn(move || {
        // Each answer causes a request, until 50.
        while let Some(event) = client.next(None) {
            match event.what {
                What::Opened { .. } if c.is(&event) => _ = client.request(c, event.link, 0),
                What::Message(Message::Answer { body, .. }) => {
                    let n: u32 = body.parse().unwrap();
                    if n < 50 {
                        client.request(c, event.link, n).unwrap();
                    }
                }
                What::Message(Message::Request { .. }) => return,
                _ => {}
            }
        }
    });
    let both = [here("client", "own"), here("server", "talk")];
    let busy = Quiet::new("test", both.clone()).wait(Duration::from_millis(500));
    let busy = busy.unwrap_err();
    assert!(
        busy.iter()
            .any(|busy| busy.why == WhyBusy::NotConnected("talk".into())),
        "{busy:?}"
    );
    // But if the server isn't meant to run, it is.
    Quiet::new("test", [here("client", "own")])
        .wait(LIMIT)
        .unwrap();

    let (mut server, s) = listening(&at);
    let serving = std::thread::spawn(move || {
        let mut handled = 0;
        while let Some(event) = server.next(None) {
            match event.what {
                What::Message(Message::Request { body: u32::MAX, .. }) => break,
                What::Message(Message::Request { id, body }) => {
                    handled += 1;
                    server
                        .answer(s, event.link, id, (body + 1).to_string())
                        .unwrap();
                }
                _ => {}
            }
        }
        handled
    });
    Quiet::new("test", both).wait(LIMIT).unwrap();
    // Nobody answers this one, the server ends by it.
    let mut caller = Caller::connect("test", &at.socket("talk"), LIMIT).unwrap();
    assert_eq!(caller.ask::<Talk>(u32::MAX, LIMIT), Err(CallError::Gone));
    assert_eq!(serving.join().unwrap(), 50, "quiet only after the last one");
    let mut caller = Caller::connect("test", &at.socket("own"), LIMIT).unwrap();
    let _ = caller.ask::<Talk>(1, LIMIT);
    answering.join().unwrap();
}

#[test]
fn giving_up_says_the_true_reason() {
    let (_folder, at) = Folder::new("a");
    let mut hubs = vec![];
    for name in ["one", "two"] {
        let mut hub = Hub::<Msg>::new(name);
        hub.listen::<Talk>(&at.socket(name), |m| m).unwrap();
        hubs.push(hub);
    }
    // The second one waits for somebody who should be there, and isn't.
    hubs[1]
        .connect::<Talk>("other", &at.socket("other"), |m| m)
        .unwrap();
    for mut hub in hubs {
        std::thread::spawn(move || while hub.next(None).is_some() {});
    }
    let programs = [
        (Running::new("one", &["other"]), at.socket("one")),
        (Running::new("two", &[]), at.socket("two")),
    ];
    let mut quiet = Quiet::new("test", programs);
    let expected = Busy {
        program: "two".into(),
        why: WhyBusy::NotConnected("other".into()),
    };
    assert_eq!(quiet.wait(Duration::from_secs(1)), Err(vec![expected]));
}

#[test]
fn a_hub_that_ends_lets_everybody_go() {
    let (_folder, at) = Folder::new("a");
    let (mut server, _) = listening(&at);
    let (tell, told) = std::sync::mpsc::channel();
    server.on_event(move || _ = tell.send(()));
    let connect = || {
        let stream = UnixStream::connect(at.socket("talk")).unwrap();
        stream.set_read_timeout(Some(LIMIT)).unwrap();
        stream
    };
    let silent = connect();
    let mut greeting = connect();
    greeting
        .write_all(b"{\"hello\":{\"program\":\"p\",\"link\":\"p\",\"counted\":true}}\n")
        .unwrap();
    // The connections are taken in their order, so now both are. The program never asks for the event.
    told.recv_timeout(LIMIT).unwrap();
    drop(server);
    for mut stream in [silent, greeting] {
        assert_eq!(stream.read(&mut [0]).unwrap(), 0, "the connection ended");
    }
}

#[test]
fn what_comes_behind_a_line_that_is_too_long_is_kept() {
    let (_folder, at) = Folder::new("a");
    let listener = std::os::unix::net::UnixListener::bind(at.socket("talk")).unwrap();
    let mut caller = Caller::connect("test", &at.socket("talk"), LIMIT).unwrap();
    let (mut stream, _) = listener.accept().unwrap();
    let writing = std::thread::spawn(move || {
        let mut bytes = vec![b'x'; wire::MAX_LINE + 1];
        for n in 0..3 {
            bytes.extend_from_slice(format!("\n{{\"report\":{{\"body\":[{n}]}}}}").as_bytes());
        }
        bytes.push(b'\n');
        stream.write_all(&bytes).unwrap();
        stream
    });
    assert_eq!(
        caller.report::<Talk>(LIMIT),
        Err(CallError::Unreadable(Unreadable::TooLong))
    );
    for n in 0..3 {
        assert_eq!(caller.report::<Talk>(LIMIT), Ok(vec![n]));
    }
    writing.join().unwrap();
}

#[test]
fn a_caller_gives_up() {
    let (_folder, at) = Folder::new("a");
    let nobody = Caller::connect("test", &at.socket("talk"), Duration::ZERO);
    assert!(matches!(nobody, Err(CallError::NotThere(_))));
    let (_server, _) = listening(&at);
    let mut caller = Caller::connect("test", &at.socket("talk"), LIMIT).unwrap();
    assert_eq!(
        caller.ask::<Talk>(1, Duration::from_millis(1)),
        Err(CallError::TooLate)
    );
}

#[test]
fn a_waiting_window_is_woken() {
    let (_folder, at) = Folder::new("a");
    let (mut server, _) = listening(&at);
    let (tell, told) = std::sync::mpsc::channel();
    server.on_event(move || _ = tell.send(()));
    let _client = connecting(&at);
    told.recv_timeout(LIMIT).unwrap();
    assert!(is_opened(&server.next(Some(Duration::ZERO)).unwrap()));
}

#[test]
fn what_is_sent_before_the_end_arrives() {
    let (_folder, at) = Folder::new("a");
    let (mut server, s) = listening(&at);
    let (mut client, _) = connecting(&at);
    let link = next(&mut server).link;
    server.report(s, link, vec![7; 100_000]).unwrap();
    next(&mut client);
    assert!(server.flush(LIMIT));
    drop(server);
    assert_eq!(
        next(&mut client).what,
        What::Message(Message::Report {
            body: vec![7; 100_000]
        })
    );
}

#[test]
fn the_log_goes_on_behind_the_old_one() {
    let (_folder, at) = Folder::new("a");
    for n in 0..2 {
        Log::open(&at, "server")
            .unwrap()
            .write(Some(n), "test", &"x\ny")
            .unwrap();
    }
    let text = std::fs::read_to_string(at.log("server")).unwrap();
    let lines: Vec<LogLine> = text
        .lines()
        .map(|l| wire::decode(l.as_bytes()).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (lines[1].at, lines[1].detail.as_str()),
        (Some(1), Some("x\ny"))
    );
}
