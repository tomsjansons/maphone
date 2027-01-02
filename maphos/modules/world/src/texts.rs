//! Texts on their way in both directions.
use crate::{SLOW, World, people};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{
    Answer, Device, Error, IncomingText, MAX_TEXT, MAX_WAITING, Millis, Network, PhoneNumber,
    Report, Sender, SentState, SentText, TextId, TextsReport, TextsRequest, TextsState, WallTime,
};
use sim_api::{FromPhone, MAX_SHOWN_TEXTS, WorldDone, WorldProblem};

/// Dad types this long.
pub(crate) const AFTER_REFUSING: Millis = Millis::secs(2);
const DELIVERED_AFTER: Millis = Millis::secs(2);
const SLOWLY_AFTER: Millis = Millis::secs(10);
/// Until the network notices that the phone is back.
const BACK_AFTER: Millis = Millis::secs(1);
/// How many texts can be on their way in each direction, and how many the device remembers.
const MOST: usize = 100;

#[derive(Clone, Debug)]
struct Coming {
    /// `None` while the phone can't be reached.
    due: Option<Millis>,
    /// When it was written. Later than now for one that somebody is still typing.
    written: Millis,
    from: PhoneNumber,
    body: String,
    sent: WallTime,
}

#[derive(Clone, Debug)]
struct Sent {
    id: TextId,
    to: PhoneNumber,
    body: String,
    /// `None` while the phone can't be told.
    due: Option<Millis>,
    arrives: bool,
    state: SentState,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Texts {
    last: u64,
    coming: VecDeque<Coming>,
    waiting: Vec<IncomingText>,
    sent: VecDeque<Sent>,
}

impl Texts {
    pub fn next_due(&self) -> Option<Millis> {
        let coming = self.coming.iter().filter_map(|text| text.due);
        coming
            .chain(self.sent.iter().filter_map(|text| text.due))
            .min()
    }

    pub fn on_their_way(&self) -> usize {
        self.coming.len()
    }

    /// The latest texts from the phone, the oldest first.
    pub fn latest_sent(&self) -> Vec<FromPhone> {
        let older = self.sent.len().saturating_sub(MAX_SHOWN_TEXTS);
        let latest = self.sent.iter().skip(older);
        latest
            .map(|text| FromPhone {
                id: text.id,
                to: people::name_of(Some(&text.to)),
                body: text.body.clone(),
                state: text.state,
            })
            .collect()
    }

    /// What was accepted and hasn't arrived, and what arrived and wasn't taken, each in its order.
    #[cfg(feature = "fuzz")]
    pub fn on_both_sides(&self) -> (Vec<&str>, Vec<&str>) {
        let coming = self.coming.iter().map(|text| text.body.as_str());
        let waiting = self.waiting.iter().map(|text| text.body.as_str());
        (coming.collect(), waiting.collect())
    }

    /// The text from the same person that has to arrive before one written then, if it isn't there yet. `before` is the
    /// place of the later one.
    fn older(&self, from: &PhoneNumber, written: Millis, before: usize) -> Option<&Coming> {
        let mut all = self.coming.iter().enumerate();
        all.find(|(place, text)| text.from == *from && (text.written, *place) < (written, before))
            .map(|(_, text)| text)
    }

    /// The oldest of those that should arrive now.
    fn next_to_come(&self, at: Millis) -> Option<usize> {
        let due = self.coming.iter().enumerate();
        due.filter(|(_, text)| text.due.is_some_and(|due| due <= at))
            .min_by_key(|(_, text)| text.written)
            .map(|(place, _)| place)
    }

    fn new_id(&mut self) -> TextId {
        self.last = self.last.saturating_add(1);
        TextId(self.last)
    }
}

/// Whether a text can be sent at all.
pub(crate) fn is_good(body: &str) -> bool {
    !body.is_empty() && body.chars().nth(MAX_TEXT).is_none()
}

impl World {
    fn is_reachable(&self) -> bool {
        self.network != Network::None && self.here(Device::Texts)
    }

    pub(crate) fn ask_texts(&mut self, request: TextsRequest) -> Result<Answer, Error> {
        match request {
            TextsRequest::State => {
                let sent = self
                    .texts
                    .sent
                    .iter()
                    .map(|text| SentText {
                        id: text.id,
                        state: text.state,
                    })
                    .collect();
                let waiting = self.texts.waiting.clone();
                Ok(Answer::Texts(TextsState {
                    started: self.started,
                    waiting,
                    sent,
                }))
            }
            TextsRequest::Send { to, body } => {
                if !is_good(&body) {
                    return Err(Error::BadText);
                }
                if self.network == Network::None {
                    return Err(Error::NoNetwork);
                }
                if self.texts.sent.len() >= MOST {
                    // Forget the oldest whose end is known. If there is none, the network takes no more.
                    let old = self
                        .texts
                        .sent
                        .iter()
                        .position(|text| text.state != SentState::OnItsWay);
                    self.texts.sent.remove(old.ok_or(Error::NotNow)?);
                }
                let id = self.texts.new_id();
                let wait = if self.network == SLOW {
                    SLOWLY_AFTER
                } else {
                    DELIVERED_AFTER
                };
                let arrives = to.as_str() != "112" && people::with_number(&to).is_some();
                let due = Some(self.at.plus(wait));
                self.texts.sent.push_back(Sent {
                    id,
                    to,
                    body,
                    due,
                    arrives,
                    state: SentState::OnItsWay,
                });
                Ok(Answer::TextSent { text: id })
            }
            TextsRequest::Taken { text } => {
                let place = self
                    .texts
                    .waiting
                    .iter()
                    .position(|waiting| waiting.id == text);
                self.texts.waiting.remove(place.ok_or(Error::Unknown)?);
                self.deliver_again();
                Ok(Answer::Done)
            }
        }
    }

    /// Somebody writes to the phone because of a command.
    pub(crate) fn text_from(
        &mut self,
        number: PhoneNumber,
        body: String,
    ) -> Result<WorldDone, WorldProblem> {
        if !is_good(&body) {
            return Err(WorldProblem::BadText);
        }
        let from = people::name_of(Some(&number));
        let text = Coming {
            due: None,
            written: self.at,
            from: number,
            body,
            sent: self.clock(),
        };
        let behind = self.texts.older(&text.from, text.written, usize::MAX);
        if behind.is_none() && self.is_reachable() && self.texts.waiting.len() < MAX_WAITING {
            let text = self.arrive(text);
            return Ok(WorldDone::TextArrived { text, from });
        }
        if self.texts.coming.len() >= MOST {
            return Err(WorldProblem::TooManyTexts);
        }
        self.texts.coming.push_back(text);
        self.deliver_again();
        Ok(WorldDone::TextWaits { from })
    }

    /// Somebody writes to the phone by themselves, a little later.
    pub(crate) fn text_later(&mut self, from: PhoneNumber, body: &str, wait: Millis) {
        if self.texts.coming.len() >= MOST {
            self.ignore("a text is lost: too many are on their way already");
            return;
        }
        let written = self.at.plus(wait);
        self.texts.coming.push_back(Coming {
            due: Some(written),
            written,
            from,
            body: body.into(),
            sent: self.clock().plus(wait),
        });
    }

    fn arrive(&mut self, text: Coming) -> TextId {
        let id = self.texts.new_id();
        let text = IncomingText {
            id,
            from: Sender::Number(text.from),
            body: text.body,
            sent: text.sent,
        };
        self.texts.waiting.push(text.clone());
        self.report(Report::Texts(TextsReport::Received(text)));
        id
    }

    /// The phone may be reachable again, or have room again: what waits is tried a little later.
    pub(crate) fn deliver_again(&mut self) {
        if !self.is_reachable() {
            return;
        }
        let soon = Some(self.at.plus(BACK_AFTER));
        if self.texts.waiting.len() < MAX_WAITING {
            self.texts
                .coming
                .iter_mut()
                .filter(|text| text.due.is_none())
                .for_each(|text| text.due = soon);
        }
        let held = self
            .texts
            .sent
            .iter_mut()
            .filter(|text| text.due.is_none() && text.state == SentState::OnItsWay);
        held.for_each(|text| text.due = soon);
    }

    /// Everything that arrives now.
    pub(crate) fn run_texts(&mut self) {
        let at = self.at;
        let reachable = self.is_reachable();
        let is_due = |due: Option<Millis>| due.is_some_and(|due| due <= at);
        while let Some(place) = self.texts.next_to_come(at) {
            let Some(text) = self.texts.coming.get(place) else {
                break;
            };
            // Texts from one person keep their order, so this one may have to wait for another.
            let behind = self.texts.older(&text.from, text.written, place);
            let behind = behind.map(|older| older.due);
            if reachable && self.texts.waiting.len() < MAX_WAITING && behind.is_none() {
                if let Some(text) = self.texts.coming.remove(place) {
                    self.arrive(text);
                }
            } else if let Some(text) = self.texts.coming.get_mut(place) {
                text.due = behind.flatten();
            }
        }
        let mut done = Vec::new();
        for text in self.texts.sent.iter_mut().filter(|text| is_due(text.due)) {
            text.due = None;
            if reachable {
                text.state = if text.arrives {
                    SentState::Delivered
                } else {
                    SentState::Failed
                };
                done.push((text.id, text.arrives));
            }
        }
        for (text, arrives) in done {
            let report = if arrives {
                TextsReport::Delivered { text }
            } else {
                TextsReport::Failed { text }
            };
            self.report(Report::Texts(report));
        }
    }
}
