//! Which order of messages is allowed on one connection.
use crate::{
    Answer, Answered, Call, CallId, CallState, CallsState, Device, Error, Millis, Report, Reported,
    Request, SentState, TextId, TextsReport, TextsState,
};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// A rule that was broken. The text is for whoever reads the failed test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken(pub String);

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for Broken {}

macro_rules! rule {
    ($holds:expr, $($broken:tt)+) => {
        if !$holds {
            return Err(Broken(format!($($broken)+)));
        }
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Known {
    /// Not asked yet.
    #[default]
    No,
    Here,
    Missing,
}

/// Watches one connection, from its start, and says when something comes that isn't allowed.
///
/// For tests and fuzzing of both sides. Give it every message in the order of the line. It is not for the phone itself,
/// which has to live with a device that breaks the rules. It remembers every request without an answer, so it grows.
/// Once it has said [`Broken`], what it says later means nothing.
///
/// The rules:
/// - Numbers of requests only grow. Each gets at most one answer, and one that fits.
/// - `at` never goes back.
/// - A missing device says so, and says nothing else until it is here again. Coming and going take turns.
/// - A call begins with starting or ringing here, and goes on as [`CallState::may_become`] says. Its number, direction and
///   the moment of answering stay the same. Numbers of new calls only grow.
/// - Never two active calls, and never an active one next to one that is still going out.
/// - When the calls go missing, none is left.
/// - The whole state agrees with the reports before it.
/// - A text is delivered or failed once.
/// - Nobody is woken who didn't ask for it, or too early. The alarm is never missing, whatever device is.
///
/// Reports that come before the first whole state may be about calls that began earlier, so there any state is fine.
#[derive(Clone, Debug, Default)]
pub struct Order {
    at: Millis,
    last_request: Option<u64>,
    open: BTreeMap<u64, Request>,
    devices: BTreeMap<Device, Known>,
    calls_known: bool,
    calls: Vec<Call>,
    last_call: Option<CallId>,
    sent: BTreeMap<TextId, SentState>,
    alarms: Vec<(u64, Millis)>,
}

impl Order {
    /// A new connection.
    pub fn new() -> Self {
        Self::default()
    }

    /// The calls that are going on, as far as they were told.
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }

    /// The numbers of the requests that have no answer yet.
    pub fn open_requests(&self) -> Vec<u64> {
        self.open.keys().copied().collect()
    }

    /// The phone asked something.
    pub fn asked(&mut self, id: u64, request: &Request) -> Result<(), Broken> {
        rule!(
            self.last_request.is_none_or(|last| last < id),
            "request {id} comes after {:?}",
            self.last_request
        );
        self.last_request = Some(id);
        if let Request::WakeAt { at: Some(at) } = request {
            self.alarms.push((id, *at));
        }
        self.open.insert(id, request.clone());
        Ok(())
    }

    /// The device answered.
    pub fn answered(&mut self, id: u64, answered: &Answered) -> Result<(), Broken> {
        self.time(answered.at)?;
        let request = self.open.remove(&id);
        let Some(request) = request else {
            return Err(Broken(format!("an answer to {id}, which has none to come")));
        };
        let Some(device) = request.device() else {
            return self.alarm_answered(id, &request, &answered.result);
        };
        let known = self.devices.get(&device).copied().unwrap_or_default();
        let answer = match &answered.result {
            Err(Error::Missing) => {
                rule!(
                    known != Known::Here,
                    "{device} is missing, but did not say that it is gone"
                );
                self.devices.insert(device, Known::Missing);
                return Ok(());
            }
            Err(_) => {
                rule!(known != Known::Missing, "{device} is missing, but answers");
                return Ok(());
            }
            Ok(answer) => answer,
        };
        rule!(known != Known::Missing, "{device} is missing, but answers");
        rule!(
            request.fits(answer),
            "{answer:?} doesn't answer {request:?}"
        );
        self.devices.insert(device, Known::Here);
        match (answer, &request) {
            (Answer::Calls(state), _) => self.all_calls(state),
            (Answer::CallStarted { call }, _) => {
                let known = self.calls.iter().find(|c| c.id == *call);
                let fits = known.is_none_or(|c| c.direction == crate::Direction::Out);
                rule!(fits, "{call} was started, but comes in");
                Ok(())
            }
            (Answer::Texts(state), _) => self.all_texts(state),
            (Answer::TextSent { text }, _) => {
                let new = self.sent.insert(*text, SentState::OnItsWay).is_none();
                rule!(new, "{text:?} is sent twice");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn alarm_answered(
        &mut self,
        id: u64,
        request: &Request,
        result: &Result<Answer, Error>,
    ) -> Result<(), Broken> {
        match result {
            Err(error) => rule!(*error != Error::Missing, "the alarm can't be missing"),
            Ok(answer) => {
                rule!(
                    request.fits(answer),
                    "{answer:?} doesn't answer {request:?}"
                );
                // It replaced those before it. Later ones may have been asked already.
                self.alarms.retain(|(asked, _)| *asked >= id);
            }
        }
        Ok(())
    }

    /// The device reported something.
    pub fn reported(&mut self, reported: &Reported) -> Result<(), Broken> {
        self.time(reported.at)?;
        let Some(device) = reported.report.device() else {
            return self.woken(reported.at);
        };
        let known = self.devices.get(&device).copied().unwrap_or_default();
        if let Report::Here(_) = reported.report {
            rule!(known != Known::Here, "{device} is here twice");
            self.devices.insert(device, Known::Here);
            return Ok(());
        }
        rule!(
            known != Known::Missing,
            "{device} is missing, but reports {:?}",
            reported.report
        );
        self.devices.insert(device, Known::Here);
        match &reported.report {
            Report::Call(call) => self.call(call),
            Report::Gone(_) => {
                self.devices.insert(device, Known::Missing);
                match device {
                    Device::Calls => {
                        rule!(
                            self.calls.is_empty(),
                            "calls are gone, but {:?} has not ended",
                            self.calls
                        );
                        self.calls_known = false;
                    }
                    Device::Texts => self.sent.clear(),
                    Device::Battery | Device::Network | Device::Time => {}
                }
                Ok(())
            }
            Report::Texts(TextsReport::Delivered { text }) => {
                self.text_done(*text, SentState::Delivered)
            }
            Report::Texts(TextsReport::Failed { text }) => self.text_done(*text, SentState::Failed),
            _ => Ok(()),
        }
    }

    fn woken(&mut self, at: Millis) -> Result<(), Broken> {
        let due = self.alarms.iter().any(|(_, alarm)| *alarm <= at);
        rule!(due, "woken at {at:?}, but asked for {:?}", self.alarms);
        // One that the device hasn't answered may have been on its way to it. Then it rings as well.
        let open = &self.open;
        self.alarms
            .retain(|(id, alarm)| *alarm > at || open.contains_key(id));
        Ok(())
    }

    /// To be asked when the device has finished a step: besides what holds always, at most one call is on hold and at most
    /// one is ringing here. In the middle of a swap two can be on hold.
    pub fn settled(&self) -> Result<(), Broken> {
        let count =
            |state: fn(&CallState) -> bool| self.calls.iter().filter(|c| state(&c.state)).count();
        rule!(
            count(|s| matches!(s, CallState::OnHold { .. })) <= 1,
            "two calls are on hold: {:?}",
            self.calls
        );
        rule!(
            count(|s| *s == CallState::RingingHere) <= 1,
            "two calls are ringing here: {:?}",
            self.calls
        );
        Ok(())
    }

    fn time(&mut self, at: Millis) -> Result<(), Broken> {
        rule!(at >= self.at, "time goes back from {:?} to {at:?}", self.at);
        self.at = at;
        Ok(())
    }

    fn call(&mut self, call: &Call) -> Result<(), Broken> {
        rule!(call.is_possible(), "there is no such call: {call:?}");
        rule!(
            call.state.since().is_none_or(|since| since <= self.at),
            "answered in the future: {call:?}"
        );
        match self.calls.iter_mut().find(|old| old.id == call.id) {
            Some(old) => {
                let same = old.direction == call.direction && old.number == call.number;
                rule!(same, "{old:?} became {call:?}");
                rule!(
                    old.state.may_become(call.state),
                    "{} went from {:?} to {:?}",
                    call.id,
                    old.state,
                    call.state
                );
                *old = call.clone();
            }
            None => {
                let begins =
                    call.is_beginning() && self.last_call.is_none_or(|last| last < call.id);
                rule!(
                    begins || !self.calls_known,
                    "a new call can't begin as {call:?}, after {:?}",
                    self.last_call
                );
                self.calls.push(call.clone());
            }
        }
        self.last_call = self.last_call.max(Some(call.id));
        self.calls.retain(|call| !call.state.is_over());
        self.one_talks()
    }

    fn one_talks(&self) -> Result<(), Broken> {
        let busy = self
            .calls
            .iter()
            .filter(|c| c.state.is_active() || c.state.is_going_out())
            .count();
        rule!(busy <= 1, "two calls at once: {:?}", self.calls);
        Ok(())
    }

    fn all_calls(&mut self, state: &CallsState) -> Result<(), Broken> {
        for call in &state.calls {
            let goes_on = call.is_possible() && !call.state.is_over();
            rule!(goes_on, "not a call that goes on: {call:?}");
            rule!(
                call.state.since().is_none_or(|since| since <= self.at),
                "answered in the future: {call:?}"
            );
        }
        let ordered = state.calls.is_sorted_by(|a, b| a.id < b.id);
        rule!(
            ordered,
            "calls are not in the order of their numbers: {:?}",
            state.calls
        );
        for known in &self.calls {
            rule!(
                state.calls.contains(known),
                "{known:?} was reported, but is not in {:?}",
                state.calls
            );
        }
        let more = state.calls.len() > self.calls.len();
        rule!(
            !more || !self.calls_known,
            "{:?} has calls that were never reported",
            state.calls
        );
        self.calls.clone_from(&state.calls);
        self.calls_known = true;
        self.last_call = self.last_call.max(self.calls.last().map(|call| call.id));
        self.one_talks()?;
        self.settled()
    }

    fn all_texts(&mut self, state: &TextsState) -> Result<(), Broken> {
        rule!(
            state.waiting.len() <= crate::MAX_WAITING,
            "{} texts are waiting",
            state.waiting.len()
        );
        for text in &state.sent {
            let before = self.sent.insert(text.id, text.state);
            let agrees = before.is_none_or(|before| before == text.state);
            rule!(
                agrees,
                "{:?} was {before:?}, and is {:?}",
                text.id,
                text.state
            );
        }
        Ok(())
    }

    fn text_done(&mut self, text: TextId, state: SentState) -> Result<(), Broken> {
        // One that was sent before this connection, or whose answer was lost, isn't known here.
        let before = self.sent.insert(text, state).unwrap_or(SentState::OnItsWay);
        rule!(
            before == SentState::OnItsWay,
            "{text:?} was {before:?}, and is now {state:?}"
        );
        Ok(())
    }
}
