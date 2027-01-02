//! A program that `sim` waits for, played by the test. It says for a while that it isn't done, so waiting too little shows each time, and
//! not only when the processor is busy.
use super::*;
use sim::{Process, Stat};
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use wire::{Counts, Line, LinkCounts, decode, encode};

/// How often it says so.
const TIMES: u32 = 10;

/// Listens there, and answers the question for its counts with these. Gives how often it was asked.
fn answers(socket: PathBuf, counts: fn(u32) -> Counts) -> Arc<AtomicU32> {
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(socket).unwrap();
    let asked = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let count = Arc::clone(&count);
            std::thread::spawn(move || answer(stream.unwrap(), &count, counts));
        }
    });
    asked
}

fn answer(mut stream: UnixStream, asked: &AtomicU32, counts: fn(u32) -> Counts) {
    for line in BufReader::new(stream.try_clone().unwrap()).lines() {
        let Ok(line) = line else { return };
        if let Ok(Line::AskCounts) = decode::<Line<(), (), ()>>(line.as_bytes()) {
            let counts = counts(asked.fetch_add(1, Ordering::SeqCst));
            let line = encode(&Line::<(), (), ()>::Counts(counts)).unwrap();
            if stream.write_all(&line).is_err() {
                return;
            }
        }
    }
}

fn counts(program: &str, with: Option<&str>, sent: u32) -> Counts {
    let link = with.map(|with| LinkCounts {
        link: "made-up".into(),
        with: with.into(),
        sent: sent.into(),
        handled: 0,
    });
    Counts {
        program: program.into(),
        links: link.into_iter().collect(),
        missing: vec![],
    }
}

/// A process that runs and does nothing, for the list. `stop` ends it.
fn sleeper() -> Process {
    let pid = Command::new("sleep").arg("1000").spawn().unwrap().id();
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let began = Stat::read(&stat).unwrap().began;
    Process { pid, began }
}

#[test]
fn kill_waits_until_the_others_have_noticed() {
    let phone = Phone::start();
    phone.does("kill controls");
    // These controls still have a connection to the phone when it is long gone.
    let asked = answers(phone.0.join("run/controls.sock"), |n| {
        counts("controls", (n < TIMES).then_some("phone"), 0)
    });
    let path = phone.0.join("run/programs.json");
    let mut list: sim::List = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    list.set(scenario::Program::Controls, Some(sleeper()));
    fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
    phone.does("kill phone");
    assert!(asked.load(Ordering::SeqCst) > TIMES);
}

#[test]
fn each_command_waits_for_whoever_records() {
    let phone = Phone::start();
    // It is busy, as its counts change.
    let asked = answers(phone.0.join("run/record.sock"), |n| {
        counts("record", Some("nobody"), n.min(TIMES))
    });
    let recorder = serde_json::to_vec(&sleeper()).unwrap();
    fs::write(phone.0.join("run/record.json"), recorder).unwrap();
    phone.does("battery 33");
    assert!(asked.load(Ordering::SeqCst) > TIMES);
    // Or `stop` would wait for it to end by itself.
    fs::remove_file(phone.0.join("run/record.json")).unwrap();
}
