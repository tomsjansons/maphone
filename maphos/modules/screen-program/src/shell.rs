//! The sockets, the pictures in files, and the log. It decides nothing.
//!
//! [`main`] is a whole program, with or without a window. The window is in `window.rs`, has a loop of its own, and uses [`Running`]: it is
//! woken through [`Running::on_event`], calls [`Running::next`] with no time until that is `false`, hands in the mouse with
//! [`Running::input`], and draws when [`Program::revision`] has grown.
use crate::window;
use crate::{App, Event, Options, Outcome, Program, Reply, RequestOf};
use serde::Serialize;
use sim_api::{ScreenCommand, ScreenDone, ScreenProblem, ScreenProtocol, ScreenReport};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::process::ExitCode;
use std::string::{String, ToString};
use std::time::Duration;
use std::vec::Vec;
use std::{eprintln, format, fs, io};
use ui::{Input, Ui};
use wire::shell::{Event as HubEvent, Hub, Instance, LinkId, Log, NotSent, Port, What};
use wire::{Message, MessageOf, Protocol};

/// Who a program is, and whom it talks to.
#[derive(Clone, Copy, Debug)]
pub struct Names {
    /// Its own name, also of its log.
    pub program: &'static str,
    /// The socket it connects to, such as `phone`.
    pub other: &'static str,
    /// The socket it listens on for `sim`, such as `screen`.
    pub own: &'static str,
    /// Its window, if it has one.
    pub look: Look,
}

/// How a program looks in a window.
#[derive(Clone, Copy, Debug)]
pub enum Look {
    /// Like a device: the screen has its size, and the window is made around it.
    Device {
        /// What the desktop calls it.
        title: &'static str,
    },
    /// Like any program of a desktop: the screen is as large as the window.
    Filled {
        /// What the desktop calls it.
        title: &'static str,
        /// At the beginning, for a display with 100 %.
        width: u32,
        /// The same.
        height: u32,
    },
}

/// Reads the command line, and runs until it is killed. With a window, also until that is closed or the desktop is gone: then it is a
/// success.
pub fn main<A: App>(names: Names, app: A) -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let options = match Options::read(&words) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{}: {why}\n{0} {}", names.program, Options::USAGE);
            return ExitCode::from(2);
        }
    };
    let result = Running::start(names, &options, app).map_err(|why| why.to_string());
    let result = result.and_then(|mut running| {
        if options.window {
            return window::ended(names.program, window::show(running, &options.screen));
        }
        while running.next(None) {}
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{}: {why}", names.program);
            ExitCode::FAILURE
        }
    }
}

#[allow(clippy::large_enum_variant)] // It is taken apart at once, and never kept.
enum Any<P: Protocol> {
    Other(MessageOf<P>),
    Sim(MessageOf<ScreenProtocol>),
}

/// A program with its connections.
pub struct Running<A: App> {
    pub(crate) names: Names,
    program: Program<A>,
    hub: Hub<Any<A::Protocol>>,
    other: Port<A::Protocol>,
    sims: Port<ScreenProtocol>,
    /// The connection to the other program, if there is one.
    link: Option<LinkId>,
    /// What it was asked and hasn't answered.
    asked: BTreeMap<u64, RequestOf<A>>,
    watchers: BTreeSet<LinkId>,
    log: Log,
}

impl<A: App> Running<A> {
    /// Opens the sockets. Fails if the same program runs in this folder already.
    pub fn start(names: Names, options: &Options, app: A) -> io::Result<Self> {
        let instance = Instance::open(&options.instance)?;
        let named =
            |name: &str, e: io::Error| io::Error::new(e.kind(), format!("{name}.sock: {e}"));
        let mut hub = Hub::new(names.program);
        let sims = hub
            .listen(&instance.socket(names.own), Any::Sim)
            .map_err(|e| named(names.own, e))?;
        let log = Log::open(&instance, names.program)?;
        let other = hub
            .connect(names.other, &instance.socket(names.other), Any::Other)
            .map_err(|e| named(names.other, e))?;
        let mut running = Self {
            names,
            program: Program::new(Ui::new(), app, options.screen),
            hub,
            other,
            sims,
            link: None,
            asked: BTreeMap::new(),
            watchers: BTreeSet::new(),
            log,
        };
        let screen = &options.screen;
        running.note("start", &(screen.width, screen.height, screen.scale));
        Ok(running)
    }

    /// The program, to draw it.
    pub fn program(&mut self) -> &mut Program<A> {
        &mut self.program
    }

    /// Calls `wake` from another thread whenever [`Running::next`] may have something to do.
    pub fn on_event(&mut self, wake: impl Fn() + Send + 'static) {
        self.hub.on_event(wake);
    }

    /// Waits for the next message and handles it. `false` if none came within `wait`. With `None` it waits for ever.
    pub fn next(&mut self, wait: Option<Duration>) -> bool {
        let Some(event) = self.hub.next(wait) else {
            return false;
        };
        if self.other.is(&event) {
            self.other_program(event);
        } else {
            self.sim(event);
        }
        true
    }

    /// The mouse or the keys of a window.
    pub fn input(&mut self, input: Input) {
        let outcome = self.program.input(input);
        self.carry_out(outcome);
    }

    /// A command that comes from here and not from a socket, such as the power button of a window.
    pub fn command(&mut self, command: ScreenCommand) -> Result<ScreenDone, ScreenProblem> {
        let (reply, outcome) = self.program.command(command);
        self.carry_out(outcome);
        match reply {
            Reply::Say(done) => done,
            Reply::Write { png, done } => match fs::write(&done.file, png) {
                Ok(()) => Ok(ScreenDone::Screenshot(done)),
                Err(why) => Err(ScreenProblem::Write {
                    file: done.file,
                    why: why.to_string(),
                }),
            },
        }
    }

    fn other_program(&mut self, event: HubEvent<Any<A::Protocol>>) {
        let event = match event.what {
            What::Opened { with, .. } => {
                self.note("connected", &with);
                self.link = Some(event.link);
                Event::Connected
            }
            What::Closed => {
                let other = self.names.other;
                self.note("lost", &other);
                self.link = None;
                self.asked.clear();
                Event::Lost
            }
            What::Message(Any::Other(Message::Report { body })) => Event::Reported(body),
            What::Message(Any::Other(Message::Answer { id, body })) => {
                let Some(request) = self.asked.remove(&id) else {
                    return self.note("unexpected", &"an answer to nothing");
                };
                self.note("answer", &body);
                let answer = body;
                Event::Answered { request, answer }
            }
            What::Message(_) => return self.note("unexpected", &"not a message for here"),
            What::Unreadable(why) => return self.note("unreadable", &why),
            What::Refused { id, error } => {
                self.note("refused", &(id, error));
                let Some(request) = id.and_then(|id| self.asked.remove(&id)) else {
                    return;
                };
                Event::Unanswered { request }
            }
        };
        let requests = self.program.step(event);
        self.ask(requests);
    }

    fn sim(&mut self, event: HubEvent<Any<A::Protocol>>) {
        let link = event.link;
        match event.what {
            What::Message(Any::Sim(Message::Request { id, body })) => {
                self.note("command", &body);
                let watches = body == ScreenCommand::Watch;
                let reply = self.command(body);
                // A tree is long, and can be asked for again.
                if !matches!(reply, Ok(ScreenDone::Tree(_))) {
                    self.note("reply", &reply);
                }
                let sent = self.hub.answer(self.sims, link, id, reply);
                self.check(sent);
                if watches {
                    self.watchers.insert(link);
                }
            }
            What::Closed => _ = self.watchers.remove(&link),
            What::Opened { .. } => {}
            What::Message(_) => self.note("unexpected", &"not a message for here"),
            What::Unreadable(why) => self.note("unreadable", &why),
            What::Refused { id, error } => self.note("refused", &(id, error)),
        }
    }

    fn carry_out(&mut self, outcome: Outcome<RequestOf<A>>) {
        if let Some(report) = outcome.report {
            self.tell(&report);
        }
        self.ask(outcome.requests);
    }

    fn tell(&mut self, report: &ScreenReport) {
        self.note("done", report);
        for link in self.watchers.clone() {
            let sent = self.hub.report(self.sims, link, report.clone());
            self.check(sent);
        }
    }

    fn ask(&mut self, requests: Vec<RequestOf<A>>) {
        let mut requests = VecDeque::from(requests);
        while let Some(request) = requests.pop_front() {
            self.note("ask", &request);
            let sent = match self.link {
                Some(link) => self.hub.request(self.other, link, request.clone()),
                None => Err(NotSent::Gone),
            };
            match sent {
                Ok(id) => _ = self.asked.insert(id, request),
                Err(why) => {
                    let too_long = matches!(why, NotSent::Unwritable(_));
                    self.check(Err(why));
                    // Otherwise the connection is lost, and the app hears of that.
                    if too_long {
                        requests.extend(self.program.step(Event::Unanswered { request }));
                    }
                }
            }
        }
    }

    /// Nothing else can be done about it: who is gone will be missed, and comes back by itself.
    fn check(&mut self, sent: Result<(), NotSent>) {
        if let Err(why) = sent {
            self.note("not_sent", &format!("{why:?}"));
        }
    }

    fn note(&mut self, event: &str, detail: &impl Serialize) {
        if let Err(why) = self.log.write(None, event, detail) {
            eprintln!("{}: can't write the log: {why}", self.names.program);
        }
    }
}
