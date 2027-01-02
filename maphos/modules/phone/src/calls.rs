//! The calls that are going on, as the device last told them, and what a screen can do with them.
use crate::devices::What;
use crate::{Phone, show};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use device_api::{
    Call, CallId, CallState, CallsRequest, Device, Direction, EndReason, Millis, PhoneNumber,
    Request, Tone,
};
use phone_api::{Action, EndedCall, Refused, ShownCall, ShownState};

#[derive(Clone, Debug, Default)]
pub(crate) struct Calls {
    all: BTreeMap<CallId, Call>,
    /// Those that the user wants to end. The phone goes on trying until they have.
    ending: BTreeSet<CallId>,
    pub last_ended: Option<EndedCall>,
}

fn is_on_hold(state: CallState) -> bool {
    matches!(state, CallState::OnHold { .. })
}

/// Whether these calls can be at the same moment.
fn is_possible<'a>(calls: impl Iterator<Item = &'a Call>) -> bool {
    let mut active = 0;
    for call in calls {
        if !call.is_possible() {
            return false;
        }
        active += usize::from(call.state.is_active());
    }
    active <= 1
}

impl Calls {
    fn any(&self, state: impl Fn(CallState) -> bool) -> bool {
        self.all.values().any(|call| state(call.state))
    }

    fn is_ringing(&self) -> bool {
        self.any(|state| state == CallState::RingingHere)
    }

    /// One active and one on hold is all a network can do.
    fn are_full(&self) -> bool {
        self.any(CallState::is_active) && self.any(is_on_hold)
    }

    /// Whether what was asked for is the case, or can't matter any more as the call is over.
    pub fn came_true(&self, action: Action, call: CallId) -> bool {
        self.all.get(&call).is_none_or(|call| match action {
            Action::Answer => call.state.since().is_some(),
            Action::Hold => is_on_hold(call.state),
            Action::Resume => call.state.is_active(),
            _ => false,
        })
    }

    /// Whether the call to this number did begin, although nobody said so.
    pub fn has_called(&self, number: &PhoneNumber) -> bool {
        let going_on = self.all.values().map(|call| (call.direction, &call.number));
        let ended = self.last_ended.iter();
        going_on
            .chain(ended.map(|call| (call.direction, &call.who.number)))
            .any(|(direction, to)| direction == Direction::Out && to.as_ref() == Some(number))
    }

    pub fn dismiss(&mut self, call: CallId) -> Result<(), Refused> {
        match &self.last_ended {
            Some(ended) if ended.id == call => self.last_ended = None,
            _ => return Err(Refused::Unknown),
        }
        Ok(())
    }

    pub fn forget_ended(&mut self) {
        self.last_ended = None;
    }

    /// When the next whole second of a call is over.
    pub fn next_second(&self, now: Millis) -> impl Iterator<Item = Millis> {
        let answered = self.all.values().filter_map(|call| call.state.since());
        answered.map(move |since| {
            since.plus(Millis::secs(
                now.since(since).whole_secs().saturating_add(1),
            ))
        })
    }
}

impl Phone {
    pub(crate) fn dial(&mut self, number: PhoneNumber) -> Result<(), Refused> {
        if !self.line.is_here(Device::Calls) {
            return Err(Refused::NoDevice(Device::Calls));
        }
        if self.line.is_dialing()
            || self.calls.any(CallState::is_going_out)
            || self.calls.is_ringing()
            || self.calls.are_full()
        {
            return Err(Refused::NotNow);
        }
        self.calls.forget_ended();
        let request = CallsRequest::Start {
            number: number.clone(),
        };
        self.ask(Request::Calls(request), What::Dial(number));
        Ok(())
    }

    fn state_of(&self, call: CallId) -> Result<CallState, Refused> {
        let there = self.calls.all.get(&call).map(|call| call.state);
        there.ok_or(if self.line.is_here(Device::Calls) {
            Refused::Unknown
        } else {
            Refused::NoDevice(Device::Calls)
        })
    }

    /// Everything that can be done to a call, but for tones. What can't work isn't asked of the device.
    pub(crate) fn act(&mut self, action: Action, call: CallId) -> Result<(), Refused> {
        let state = self.state_of(call)?;
        let waits = self.calls.any(CallState::is_going_out);
        let (possible, request) = match action {
            Action::Answer => (
                state == CallState::RingingHere && !waits && !self.calls.are_full(),
                CallsRequest::Answer { call },
            ),
            Action::Hold => (
                state.is_active() && !self.calls.is_ringing() && !self.calls.are_full(),
                CallsRequest::Hold { call },
            ),
            Action::Resume => (
                is_on_hold(state) && !self.calls.is_ringing() && !waits,
                CallsRequest::Resume { call },
            ),
            _ => {
                self.hang_up(call);
                return Ok(());
            }
        };
        if !possible {
            return Err(Refused::NotNow);
        }
        let what = What::Call(action, call);
        // Pressed twice means the same as once.
        if !self.line.is_open(&what) {
            self.ask(Request::Calls(request), what);
        }
        Ok(())
    }

    pub(crate) fn tone(&mut self, call: CallId, tone: Tone) -> Result<(), Refused> {
        if !self.state_of(call)?.is_active() {
            return Err(Refused::NotNow);
        }
        let request = CallsRequest::Tone { call, tone };
        self.ask(Request::Calls(request), What::Call(Action::Tone, call));
        Ok(())
    }

    fn hang_up(&mut self, call: CallId) {
        self.calls.ending.insert(call);
        self.hang_up_request(call);
    }

    pub(crate) fn hang_up_all(&mut self) {
        for call in self.calls.all.keys().copied().collect::<Vec<_>>() {
            self.hang_up(call);
        }
    }

    /// The device tells of one call.
    pub(crate) fn call_is(&mut self, call: Call) {
        let (id, state) = (call.id, call.state);
        let others = self.calls.all.values().filter(|other| other.id != id);
        if !is_possible(others.chain([&call])) {
            // Believe nothing of it, and ask how things really are.
            self.ignore("there can't be such a call");
            return self.check(Device::Calls);
        }
        if let CallState::Ended { reason } = state {
            match self.calls.all.remove(&id) {
                Some(before) => self.ended(&before, Some(reason)),
                None => self.ignore("a call ended that wasn't known"),
            }
        } else if self.calls.all.insert(id, call).is_none() {
            self.began(id);
        }
    }

    /// The device tells of all calls. `false` if that can't be, and nothing was done.
    pub(crate) fn all_calls(&mut self, calls: Vec<Call>) -> bool {
        if !is_possible(calls.iter()) || calls.iter().any(|call| call.state.is_over()) {
            return false;
        }
        let new = calls.into_iter().map(|call| (call.id, call)).collect();
        let before = core::mem::replace(&mut self.calls.all, new);
        for call in before.values() {
            if !self.calls.all.contains_key(&call.id) {
                self.ended(call, None);
            }
        }
        for id in self.calls.all.keys().copied().collect::<Vec<_>>() {
            if !before.contains_key(&id) {
                self.began(id);
            }
            if self.calls.ending.contains(&id) {
                self.hang_up_request(id);
            }
        }
        true
    }

    fn began(&mut self, id: CallId) {
        self.calls.last_ended = None;
        if !self.on {
            self.hang_up(id);
        }
    }

    fn ended(&mut self, call: &Call, reason: Option<EndReason>) {
        self.calls.ending.remove(&call.id);
        if !self.on {
            return;
        }
        self.calls.last_ended = Some(EndedCall {
            id: call.id,
            who: show::who(&self.names, call.number.clone()),
            direction: call.direction,
            reason,
            seconds: call
                .state
                .since()
                .map(|since| self.now.since(since).whole_secs()),
        });
    }

    /// The device is gone, and whether the calls go on nobody knows. If it was only silent, those that the user wants to end
    /// are still to be ended.
    pub(crate) fn lose_calls(&mut self) {
        let ending = self.calls.ending.clone();
        let mut calls: Vec<Call> = core::mem::take(&mut self.calls.all).into_values().collect();
        // Only one can be shown as the last. Let it be the one somebody was talking in.
        calls.sort_by_key(|call| call.state.is_active());
        for call in &calls {
            self.ended(call, None);
        }
        self.calls.ending = ending;
    }

    /// From now on the numbers of calls may mean others.
    pub(crate) fn forget_call_numbers(&mut self) {
        self.calls.ending.clear();
    }

    pub(crate) fn shown_calls(&self) -> Vec<ShownCall> {
        let shown = |call: &Call| {
            let seconds = |since| self.now.since(since).whole_secs();
            let state = match call.state {
                CallState::Starting => ShownState::Starting,
                CallState::RingingThere => ShownState::RingingThere,
                CallState::RingingHere => ShownState::RingingHere,
                CallState::Active { since } => ShownState::Active {
                    seconds: seconds(since),
                },
                CallState::OnHold { since } => ShownState::OnHold {
                    seconds: seconds(since),
                },
                CallState::Ended { .. } => return None,
            };
            Some(ShownCall {
                id: call.id,
                who: show::who(&self.names, call.number.clone()),
                direction: call.direction,
                state,
            })
        };
        self.calls.all.values().filter_map(shown).collect()
    }
}
