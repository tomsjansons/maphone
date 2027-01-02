//! A plain screen for the phone service. See README.md.
#![no_std]
#![warn(missing_docs)]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod can;
#[cfg(feature = "fuzz")]
mod fuzzing;
mod names;
mod pages;
#[cfg(feature = "std")]
pub mod shell;
mod words;

#[cfg(feature = "fuzz")]
pub use fuzzing::{fuzz, fuzz_with};

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{MAX_TEXT, PhoneNumber, Sender};
use phone_api::{Ask, PhoneProtocol, Power, Refused, Snapshot};
use screen_program::{App, Event, EventOf};
use ui::Element;

/// The digits of a number, without the `+`.
const MAX_DIGITS: usize = 80;

/// Everything the screen remembers by itself. All else is in the snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TestScreen {
    /// What the phone showed last. `None` without a connection.
    shown: Option<Snapshot>,
    /// What is seen while there is no call.
    page: Page,
    /// Whether the keys for tones are shown in a call.
    keys: bool,
    /// Something the phone refused, to be read once.
    notice: Option<String>,
    /// What the phone was asked and hasn't answered yet.
    waiting: Vec<Ask>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Dialer {
        number: String,
    },
    Texts {
        with: Sender,
        /// What is typed and not sent.
        draft: String,
    },
}

/// What can be done on this screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Ask the phone this.
    Ask(Ask),
    /// Go to the first page.
    Home,
    /// Go to the page where a number can be typed.
    Dialer,
    /// Go to the texts with somebody.
    Texts(Sender),
    /// The number was changed to this.
    Number(String),
    /// A key of the dialer.
    Digit(char),
    /// Take away the last digit.
    Delete,
    /// The text was changed to this.
    Draft(String),
    /// Show the keys for tones, or hide them.
    Keys(bool),
    /// The notice was read.
    DismissNotice,
}

impl App for TestScreen {
    type Action = Action;
    type Protocol = PhoneProtocol;

    fn is_on(&self) -> bool {
        let power = self.shown.as_ref().map(|shown| shown.power);
        power != Some(Power::Off)
    }

    fn is_connected(&self) -> bool {
        self.shown.is_some()
    }

    fn view(&self) -> Element<Action> {
        pages::view(self)
    }

    fn step(&mut self, event: EventOf<Self>) -> Vec<Ask> {
        match event {
            // The phone shows itself without being asked.
            Event::Connected => Vec::new(),
            Event::Lost => {
                self.shown = None;
                self.keys = false;
                let waiting = core::mem::take(&mut self.waiting);
                if waiting.iter().any(is_text) {
                    self.notice =
                        Some("The phone went away. Look whether your text was sent".into());
                }
                Vec::new()
            }
            Event::Reported(snapshot) => {
                self.shown = Some(snapshot);
                if !self.is_on() {
                    self.page = Page::Home;
                    self.notice = None;
                }
                let calls = self.shown.iter().flat_map(|shown| &shown.calls);
                self.keys &= calls.into_iter().any(can::tone);
                self.seen()
            }
            Event::Answered { request, answer } => {
                self.answered(&request, answer);
                Vec::new()
            }
            Event::Unanswered { request } => {
                self.no_longer(&request);
                if self.is_on() {
                    self.notice = Some(words::unanswered(&request));
                }
                Vec::new()
            }
            Event::Did(action) => self.did(action),
        }
    }

    fn power(&mut self) -> Option<Vec<Ask>> {
        let power = self.shown.as_ref().map(|shown| shown.power);
        Some(match power {
            Some(Power::On) => self.ask(Ask::TurnOff),
            Some(Power::Off) => self.ask(Ask::TurnOn),
            None => Vec::new(),
        })
    }
}

impl TestScreen {
    /// A tap comes twice more easily than one thinks. So the same isn't asked again before it is answered, but for tones, as
    /// 5 and 5 is 55.
    fn ask(&mut self, ask: Ask) -> Vec<Ask> {
        if !matches!(ask, Ask::Tone { .. }) && self.waiting.contains(&ask) {
            return Vec::new();
        }
        self.waiting.push(ask.clone());
        Vec::from([ask])
    }

    /// It isn't waited for any more, so it can be asked again.
    fn no_longer(&mut self, ask: &Ask) {
        if let Some(place) = self.waiting.iter().position(|waiting| waiting == ask) {
            self.waiting.remove(place);
        }
    }

    fn answered(&mut self, ask: &Ask, answer: Result<(), Refused>) {
        self.no_longer(ask);
        let on = self.is_on();
        match (answer, &mut self.page, ask) {
            (Ok(()), Page::Dialer { .. }, Ask::Dial { .. }) => self.page = Page::Home,
            (Ok(()), Page::Texts { with, draft }, Ask::SendText { to, body })
                if *with == Sender::Number(to.clone()) && draft == body =>
            {
                draft.clear();
            }
            (Err(why), ..) if on => {
                if let Some(what) = words::refused(ask, why) {
                    self.notice = Some(what);
                }
            }
            _ => {}
        }
    }

    fn did(&mut self, action: Action) -> Vec<Ask> {
        match action {
            Action::Ask(ask) => return self.ask(ask),
            Action::Home => self.page = Page::Home,
            Action::Dialer => {
                self.page = Page::Dialer {
                    number: String::new(),
                }
            }
            Action::Texts(with) => {
                let draft = String::new();
                self.page = Page::Texts { with, draft };
                return self.seen();
            }
            Action::Number(typed) => {
                if let Page::Dialer { number } = &mut self.page {
                    *number = digits(&typed);
                }
            }
            Action::Digit(digit) => {
                if let Page::Dialer { number } = &mut self.page {
                    *number = digits(&format!("{number}{digit}"));
                }
            }
            Action::Delete => {
                if let Page::Dialer { number } = &mut self.page {
                    number.pop();
                }
            }
            Action::Draft(typed) => {
                if let Page::Texts { draft, .. } = &mut self.page {
                    *draft = typed.chars().take(MAX_TEXT).collect();
                }
            }
            Action::Keys(shown) => self.keys = shown,
            Action::DismissNotice => self.notice = None,
        }
        Vec::new()
    }

    /// Tells the phone that the texts on the screen were read. Only when there is a new snapshot or another page, so that the
    /// two can't keep each other busy.
    fn seen(&mut self) -> Vec<Ask> {
        let (Some(shown), Page::Texts { with, .. }) = (&self.shown, &self.page) else {
            return Vec::new();
        };
        let mut threads = shown.threads.iter();
        let unread = threads.any(|thread| thread.with == *with && thread.unread > 0);
        if pages::shows_calls(shown) || !unread {
            return Vec::new();
        }
        let with = with.clone();
        self.ask(Ask::MarkRead { with })
    }
}

fn is_text(ask: &Ask) -> bool {
    matches!(ask, Ask::SendText { .. } | Ask::SendAgain { .. })
}

/// What of it can be in a number: digits, `*`, `#`, and a `+` in front.
fn digits(typed: &str) -> String {
    let mut number = String::new();
    let mut digits = 0;
    for letter in typed.chars() {
        let digit = matches!(letter, '0'..='9' | '*' | '#');
        if digit && digits < MAX_DIGITS {
            digits += 1;
            number.push(letter);
        } else if letter == '+' && number.is_empty() {
            number.push(letter);
        }
    }
    number
}

/// The number that is typed, if it is one.
fn number(typed: &str) -> Option<PhoneNumber> {
    PhoneNumber::new(typed).ok()
}
