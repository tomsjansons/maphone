//! Calls, and what the people at the other end do.
use crate::people::{self, Habit};
use crate::{World, texts};
use alloc::vec::Vec;
use device_api::{
    Answer, Call, CallId, CallState, CallsRequest, CallsState, Direction, EndReason, Error, Millis,
    Network, PhoneNumber, Report,
};
use sim_api::{OtherSide, Who, WorldDone, WorldProblem};

/// Until the other phone rings.
const RINGS_AFTER: Millis = Millis::secs(1);
/// The network lets an outgoing call ring for so long.
const NETWORK_GIVES_UP: Millis = Millis::secs(60);
/// Somebody who calls waits for so long.
const CALLER_GIVES_UP: Millis = Millis::secs(45);

/// What the other end, or the network, does next by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Ring,
    Answer,
    End(EndReason),
}

#[derive(Clone, Debug)]
struct Line {
    call: Call,
    began: Millis,
    habit: Option<Habit>,
    next: Option<(Millis, Next)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Calls {
    lines: Vec<Line>,
    last: u64,
}

impl Calls {
    pub fn next_due(&self) -> Option<Millis> {
        self.lines
            .iter()
            .filter_map(|line| line.next)
            .map(|(due, _)| due)
            .min()
    }

    pub fn all(&self) -> Vec<Call> {
        self.lines.iter().map(|line| line.call.clone()).collect()
    }

    fn new_id(&mut self) -> CallId {
        self.last = self.last.saturating_add(1);
        CallId(self.last)
    }

    fn find(&self, state: impl Fn(CallState) -> bool) -> Option<CallId> {
        self.lines
            .iter()
            .find(|line| state(line.call.state))
            .map(|line| line.call.id)
    }

    fn state(&self, id: CallId) -> Result<CallState, Error> {
        self.lines
            .iter()
            .find(|line| line.call.id == id)
            .map(|line| line.call.state)
            .ok_or(Error::Unknown)
    }
}

fn is_on_hold(state: CallState) -> bool {
    matches!(state, CallState::OnHold { .. })
}

impl World {
    /// The only place where a call changes. So every change is reported, and none that isn't drawn can happen.
    fn change(&mut self, id: CallId, state: CallState) {
        let Some(line) = self.calls.lines.iter_mut().find(|line| line.call.id == id) else {
            return;
        };
        if !line.call.state.may_become(state) {
            self.ignore("a call can't change like that");
            return;
        }
        line.call.state = state;
        let call = line.call.clone();
        if state.is_over() {
            self.calls.lines.retain(|line| line.call.id != id);
        }
        self.report(Report::Call(call));
    }

    fn end(&mut self, id: CallId, reason: EndReason) {
        self.change(id, CallState::Ended { reason });
    }

    /// Answered, here or there. Nothing else may be active by now.
    fn connect(&mut self, id: CallId) {
        let at = self.at;
        if let Some(line) = self.calls.lines.iter_mut().find(|line| line.call.id == id) {
            line.next = match (line.call.direction, line.habit) {
                (
                    Direction::Out,
                    Some(Habit::Answers {
                        hangs_up_after: Some(after),
                        ..
                    }),
                ) => Some((at.plus(after), Next::End(EndReason::HungUpThere))),
                _ => None,
            };
        }
        self.change(id, CallState::Active { since: at });
    }

    /// Puts the active call on hold, if there is one.
    fn make_room(&mut self) {
        let active = self
            .calls
            .lines
            .iter()
            .find(|line| line.call.state.is_active());
        if let Some((id, since)) =
            active.and_then(|line| Some((line.call.id, line.call.state.since()?)))
        {
            self.change(id, CallState::OnHold { since });
        }
    }

    pub(crate) fn ask_calls(&mut self, request: CallsRequest) -> Result<Answer, Error> {
        let going_out = self.calls.find(CallState::is_going_out).is_some();
        let active = self.calls.find(CallState::is_active).is_some();
        let held = self.calls.find(is_on_hold).is_some();
        let ringing = self.calls.find(|s| s == CallState::RingingHere).is_some();
        match request {
            CallsRequest::State => {
                return Ok(Answer::Calls(CallsState {
                    calls: self.calls.all(),
                }));
            }
            CallsRequest::Start { number } => {
                if going_out || ringing {
                    return Err(Error::NotNow);
                }
                if active && held {
                    return Err(Error::TooManyCalls);
                }
                return Ok(Answer::CallStarted {
                    call: self.start(number),
                });
            }
            CallsRequest::Answer { call } => {
                if self.calls.state(call)? != CallState::RingingHere || going_out {
                    return Err(Error::NotNow);
                }
                if active && held {
                    return Err(Error::TooManyCalls);
                }
                self.make_room();
                self.connect(call);
            }
            CallsRequest::HangUp { call } => {
                self.calls.state(call)?;
                self.end(call, EndReason::HungUpHere);
            }
            CallsRequest::Hold { call } => {
                let CallState::Active { since } = self.calls.state(call)? else {
                    return Err(Error::NotNow);
                };
                // A real modem would take this, and the next one, as answering the one that rings.
                if ringing {
                    return Err(Error::NotNow);
                }
                if held {
                    return Err(Error::TooManyCalls);
                }
                self.change(call, CallState::OnHold { since });
            }
            CallsRequest::Resume { call } => {
                let CallState::OnHold { since } = self.calls.state(call)? else {
                    return Err(Error::NotNow);
                };
                if going_out || ringing {
                    return Err(Error::NotNow);
                }
                self.make_room();
                self.change(call, CallState::Active { since });
            }
            CallsRequest::Tone { call, .. } => {
                if !self.calls.state(call)?.is_active() {
                    return Err(Error::NotNow);
                }
            }
        }
        Ok(Answer::Done)
    }

    /// The phone calls somebody.
    fn start(&mut self, number: PhoneNumber) -> CallId {
        self.make_room();
        let id = self.calls.new_id();
        let person = people::with_number(&number);
        let call = Call {
            id,
            direction: Direction::Out,
            number: Some(number),
            state: CallState::Starting,
        };
        let next = match person.map(|person| person.habit) {
            Some(Habit::Busy { after }) => Next::End(EndReason::Busy).after(self.at, after),
            _ => Next::Ring.after(self.at, RINGS_AFTER),
        };
        let habit = person.map(|person| person.habit);
        self.calls.lines.push(Line {
            call: call.clone(),
            began: self.at,
            habit,
            next,
        });
        self.report(Report::Call(call));
        if self.network == Network::None {
            self.end(id, EndReason::NoNetwork);
        } else if person.is_none() {
            self.end(id, EndReason::Failed);
        }
        id
    }

    /// Everything that the other ends do by themselves now.
    pub(crate) fn run_calls(&mut self) {
        let at = self.at;
        while let Some(line) = self
            .calls
            .lines
            .iter_mut()
            .find(|line| line.next.is_some_and(|(due, _)| due <= at))
        {
            let id = line.call.id;
            let (began, habit) = (line.began, line.habit);
            match line.next.take() {
                Some((_, Next::Ring)) => {
                    line.next = match habit {
                        Some(Habit::Answers { after, .. }) => Next::Answer.after(began, after),
                        Some(Habit::Refuses { after, .. }) => {
                            Next::End(EndReason::Refused).after(began, after)
                        }
                        _ => Next::End(EndReason::NoAnswer).after(began, NETWORK_GIVES_UP),
                    };
                    self.change(id, CallState::RingingThere);
                }
                Some((_, Next::Answer)) => self.connect(id),
                Some((_, Next::End(reason))) => {
                    let who = line.call.number.clone();
                    self.end(id, reason);
                    if let (EndReason::Refused, Some(Habit::Refuses { text, .. }), Some(number)) =
                        (reason, habit, who)
                    {
                        self.text_later(number, text, texts::AFTER_REFUSING);
                    }
                }
                None => {}
            }
        }
    }

    /// Somebody calls the phone.
    pub(crate) fn call_from(
        &mut self,
        number: Option<PhoneNumber>,
    ) -> Result<WorldDone, WorldProblem> {
        let from = people::name_of(number.as_ref());
        if self
            .calls
            .lines
            .iter()
            .any(|line| line.call.number == number)
        {
            return Err(WorldProblem::AlreadyTalking(from));
        }
        if self
            .calls
            .find(|state| state == CallState::RingingHere)
            .is_some()
        {
            return Err(WorldProblem::Busy);
        }
        let id = self.calls.new_id();
        let call = Call {
            id,
            direction: Direction::In,
            number,
            state: CallState::RingingHere,
        };
        let next = Next::End(EndReason::HungUpThere).after(self.at, CALLER_GIVES_UP);
        self.calls.lines.push(Line {
            call: call.clone(),
            began: self.at,
            habit: None,
            next,
        });
        self.report(Report::Call(call));
        Ok(WorldDone::Calling { call: id, from })
    }

    /// The other end of a call does something because of a command.
    pub(crate) fn other_side(
        &mut self,
        who: Option<Option<PhoneNumber>>,
        does: OtherSide,
    ) -> Result<WorldDone, WorldProblem> {
        let mut meant = self
            .calls
            .lines
            .iter()
            .filter(|line| who.as_ref().is_none_or(|n| *n == line.call.number));
        let line = match (meant.next(), meant.next()) {
            (None, _) => return Err(WorldProblem::NoCall),
            (Some(line), None) => line,
            _ => {
                let all = self
                    .calls
                    .lines
                    .iter()
                    .map(|line| people::name_of(line.call.number.as_ref()));
                return Err(WorldProblem::WhichCall(all.collect()));
            }
        };
        let (id, state) = (line.call.id, line.call.state);
        let with = people::name_of(line.call.number.as_ref());
        match does {
            OtherSide::Answers if state.is_going_out() => {
                if state == CallState::Starting {
                    self.change(id, CallState::RingingThere);
                }
                self.connect(id);
            }
            OtherSide::HangsUp if state.is_going_out() => self.end(id, EndReason::Refused),
            OtherSide::HangsUp => self.end(id, EndReason::HungUpThere),
            OtherSide::LosesLine if !state.is_going_out() => self.end(id, EndReason::LineLost),
            OtherSide::Answers | OtherSide::LosesLine => return Err(WorldProblem::NotNow(state)),
        }
        let state = self.calls.state(id).unwrap_or(match does {
            OtherSide::LosesLine => CallState::Ended {
                reason: EndReason::LineLost,
            },
            _ if state.is_going_out() => CallState::Ended {
                reason: EndReason::Refused,
            },
            _ => CallState::Ended {
                reason: EndReason::HungUpThere,
            },
        });
        Ok(WorldDone::Call {
            call: id,
            with,
            state,
        })
    }

    /// The network or the device is lost, and all calls with it.
    pub(crate) fn lose_calls(&mut self) {
        for Call { id, state, .. } in self.calls.all() {
            self.end(
                id,
                if state.is_going_out() {
                    EndReason::NoNetwork
                } else {
                    EndReason::LineLost
                },
            );
        }
    }
}

impl Next {
    fn after(self, from: Millis, wait: Millis) -> Option<(Millis, Self)> {
        Some((from.plus(wait), self))
    }
}

/// Whom a command means. The outer `None` is for "the only call".
pub(crate) fn whom(who: Option<&Who>) -> Result<Option<Option<PhoneNumber>>, WorldProblem> {
    who.map(people::number_of).transpose().map_err(nobody)
}

pub(crate) fn nobody(name: alloc::string::String) -> WorldProblem {
    let people = people::PEOPLE
        .iter()
        .map(|person| person.name.into())
        .collect();
    WorldProblem::NobodyCalled { name, people }
}
