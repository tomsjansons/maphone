//! The shell with another program that can't read what it is asked.
use screen_program::shell::{Look, Names, Running};
use screen_program::{App, Event, EventOf, Options};
use sim_api::{ScreenCommand, ScreenDone, Target};
use std::time::{Duration, Instant};
use ui::{Element, button, column, text};
use wire::shell::{Hub, Instance};
use wire::{MessageOf, Protocol};

/// Asks for something when the button is tapped, and shows what became of it.
struct Asks {
    /// How long the request is.
    length: usize,
    told: String,
}

enum Words {}
impl Protocol for Words {
    type Request = String;
    type Answer = String;
    type Report = String;
}

/// What the other program speaks: it can't read words.
enum Numbers {}
impl Protocol for Numbers {
    type Request = u64;
    type Answer = String;
    type Report = String;
}

impl App for Asks {
    type Action = ();
    type Protocol = Words;

    fn view(&self) -> Element<()> {
        column(vec![text(self.told.clone()), button("Ask", ())])
    }

    fn step(&mut self, event: EventOf<Self>) -> Vec<String> {
        match event {
            Event::Did(()) => {
                self.told = "asked".into();
                return vec!["x".repeat(self.length)];
            }
            Event::Connected => self.told = "connected".into(),
            Event::Unanswered { request } => self.told = format!("no answer to {}", request.len()),
            _ => {}
        }
        Vec::new()
    }
}

#[test]
fn a_request_that_cannot_be_read_or_sent_is_told_to_the_app() {
    let folder = std::env::temp_dir().join(format!("screen-program-{}", std::process::id()));
    let instance = Instance::open(&folder).unwrap();
    let mut other = Hub::new("other");
    let wrap = |message: MessageOf<Numbers>| message;
    other
        .listen::<Numbers>(&instance.socket("other"), wrap)
        .unwrap();
    let names = Names {
        program: "asks",
        other: "other",
        own: "own",
        look: Look::Device { title: "Asks" },
    };
    let words = ["--instance".to_string(), folder.to_str().unwrap().into()];
    let options = Options::read(&words).unwrap();
    // The first one can't be read there, and the second is too long for a line.
    for length in [5, wire::MAX_LINE] {
        let told = String::new();
        let mut running = Running::start(names, &options, Asks { length, told }).unwrap();
        let mut until = |running: &mut Running<Asks>, what: &str| {
            let end = Instant::now() + Duration::from_secs(10);
            while running.program().app().told != what {
                assert!(Instant::now() < end, "never {what:?}");
                let short = Some(Duration::from_millis(5));
                running.next(short);
                other.next(short);
            }
        };
        until(&mut running, "connected");
        for _ in 0..2 {
            let tap = ScreenCommand::Tap(Target::Label("Ask".into()));
            let done = running.command(tap).unwrap();
            assert!(matches!(done, ScreenDone::Tapped { .. }));
            until(&mut running, &format!("no answer to {length}"));
        }
    }
    drop(other);
    std::fs::remove_dir_all(folder).unwrap();
}
