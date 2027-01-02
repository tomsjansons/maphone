//! Asking the devices, and what to do when they don't answer.
//!
//! Whatever goes wrong, the phone never guesses: it asks the device for its whole state. While that doesn't come either, it asks
//! again and again, and after two misses it says that the device is gone.
use crate::{Effect, PATIENCE, PATIENCE_TO_SEND, PAUSE, Phone};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use device_api::{
    Answer, CallId, CallsRequest, Device, Error, Millis, PhoneNumber, Report, Request, TextsReport,
    TextsRequest,
};
use phone_api::{Action, Devices, MessageId, MessageState, Presence, Why};

/// So many times in a row a device may fail to tell its state.
const MISSES: u8 = 2;

/// What a request was for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum What {
    State(Device),
    Dial(PhoneNumber),
    Call(Action, CallId),
    Send(MessageId),
    Taken(MessageId),
    Alarm,
}

impl What {
    fn device(&self) -> Option<Device> {
        match self {
            Self::State(device) => Some(*device),
            Self::Dial(_) | Self::Call(..) => Some(Device::Calls),
            Self::Send(_) | Self::Taken(_) => Some(Device::Texts),
            Self::Alarm => None,
        }
    }
}

#[derive(Clone, Debug)]
struct Open {
    what: What,
    /// When to give up. Nobody waits for the alarm: see [`Phone::nudge`].
    until: Option<Millis>,
}

/// The connection to the device layer.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    connected: bool,
    /// Requests without an answer.
    open: BTreeMap<u64, Open>,
    /// Texts whose answer didn't come in time, by the number of the request. It may still come, and says what the device
    /// calls them.
    late: BTreeMap<u64, MessageId>,
    pub devices: Devices,
    /// Those that worked before, so that they count as gone and not as missing.
    were_here: BTreeSet<Device>,
    /// Those that said themselves that they aren't there. They also say when they are back, so nobody asks until then.
    absent: BTreeSet<Device>,
    /// When to ask a device for its state again.
    again: BTreeMap<Device, Millis>,
    misses: BTreeMap<Device, u8>,
    alarm: Alarm,
}

#[derive(Clone, Copy, Debug, Default)]
struct Alarm {
    /// When it should ring.
    at: Option<Millis>,
    /// The number of the request that set it.
    id: u64,
    /// Whether the device has confirmed it.
    sure: bool,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            connected: false,
            open: BTreeMap::new(),
            late: BTreeMap::new(),
            devices: Devices::all(Presence::Asking),
            were_here: BTreeSet::new(),
            absent: BTreeSet::new(),
            again: BTreeMap::new(),
            misses: BTreeMap::new(),
            alarm: Alarm::default(),
        }
    }
}

impl Line {
    pub fn is_here(&self, device: Device) -> bool {
        self.devices.get(device) == Presence::Here
    }

    pub fn is_open(&self, what: &What) -> bool {
        self.open.values().any(|open| open.what == *what)
    }

    pub fn is_dialing(&self) -> bool {
        let dial = |open: &Open| matches!(open.what, What::Dial(_));
        self.open.values().any(dial)
    }

    fn here(&mut self, device: Device) {
        self.devices.set(device, Presence::Here);
        self.misses.remove(&device);
        self.absent.remove(&device);
        self.were_here.insert(device);
    }

    fn lost(&mut self, device: Device) {
        let presence = if self.were_here.contains(&device) {
            Presence::Gone
        } else {
            Presence::Missing
        };
        self.devices.set(device, presence);
    }
}

impl Phone {
    pub(crate) fn ask(&mut self, request: Request, what: What) {
        let id = self.new_id();
        let patience = match what {
            What::Alarm => None,
            What::Send(_) => Some(PATIENCE_TO_SEND),
            _ => Some(PATIENCE),
        };
        let until = patience.map(|patience| self.now.plus(patience));
        self.line.open.insert(id, Open { what, until });
        self.out.push(Effect::Ask { id, request });
    }

    /// Asks for the whole state now, if the device is there and isn't asked already.
    pub(crate) fn check(&mut self, device: Device) {
        if self.line.connected && !self.line.absent.contains(&device) {
            self.ask_state(device);
        }
    }

    fn ask_state(&mut self, device: Device) {
        self.line.again.remove(&device);
        if !self.line.is_open(&What::State(device)) {
            self.ask(Request::state_of(device), What::State(device));
        }
    }

    pub(crate) fn devices_came(&mut self) {
        if self.line.connected {
            self.devices_left();
        }
        self.now = Millis(0);
        self.line.connected = true;
        self.line.absent.clear();
        self.line.devices = Devices::all(Presence::Asking);
        for device in Device::ALL {
            self.ask_state(device);
        }
        self.texts_came_back();
    }

    pub(crate) fn devices_left(&mut self) {
        self.line.connected = false;
        for device in Device::ALL {
            self.forget(device);
            if self.line.devices.get(device) != Presence::Missing {
                self.line.devices.set(device, Presence::Gone);
            }
        }
        self.forget_call_numbers();
        self.line.again.clear();
        self.line.misses.clear();
        self.line.late.clear();
        self.line.alarm = Alarm::default();
        for (_, open) in core::mem::take(&mut self.line.open) {
            self.failed(open.what, Why::Gone, false);
        }
    }

    /// The device isn't there, so what it said means nothing any more.
    fn forget(&mut self, device: Device) {
        match device {
            Device::Calls => self.lose_calls(),
            Device::Texts => self.texts.lose_device(),
            Device::Battery => self.battery = None,
            Device::Network => self.network = None,
            Device::Time => self.clock = None,
        }
    }

    /// The device says itself that it isn't there.
    fn absent(&mut self, device: Device) {
        self.line.lost(device);
        self.line.absent.insert(device);
        self.line.again.remove(&device);
        self.line.misses.remove(&device);
        self.forget(device);
        if device == Device::Calls {
            self.forget_call_numbers();
        }
    }

    pub(crate) fn answered(&mut self, id: u64, result: Result<Answer, Error>) {
        if let Some(message) = self.line.late.remove(&id) {
            return self.text_answered_late(message, result);
        }
        let Some(Open { what, .. }) = self.line.open.remove(&id) else {
            return self.ignore("nobody waits for this answer any more");
        };
        match (what, result) {
            (What::Alarm, result) => {
                if self.line.alarm.id == id {
                    self.line.alarm.sure = result == Ok(Answer::Done);
                }
            }
            (what, Err(Error::Missing)) => {
                if let Some(device) = what.device() {
                    self.absent(device);
                }
                if !matches!(what, What::State(_)) {
                    self.failed(what, Why::Gone, true);
                }
            }
            (What::Taken(text), Err(Error::Unknown)) => self.texts.taken(text),
            (what, Err(error)) => self.failed(what, Why::Device(error), true),

            (What::State(Device::Calls), Ok(Answer::Calls(state))) => {
                if self.all_calls(state.calls) {
                    self.line.here(Device::Calls);
                } else {
                    let why = Why::Device(Error::Failed);
                    self.failed(What::State(Device::Calls), why, true);
                }
            }
            (What::State(Device::Texts), Ok(Answer::Texts(state))) => {
                self.line.here(Device::Texts);
                self.all_texts(state);
            }
            (What::State(Device::Battery), Ok(Answer::Battery(battery))) => {
                self.line.here(Device::Battery);
                self.battery_is(battery);
            }
            (What::State(Device::Network), Ok(Answer::Network(network))) => {
                self.line.here(Device::Network);
                self.network = Some(network);
            }
            (What::State(Device::Time), Ok(Answer::Time(time))) => {
                self.line.here(Device::Time);
                self.clock = Some((time.clock, self.now));
            }
            // Its states come as reports.
            (What::Dial(_), Ok(Answer::CallStarted { .. })) => {}
            (What::Call(..), Ok(Answer::Done)) => {}
            (What::Send(message), Ok(Answer::TextSent { text })) => self.text_sent(message, text),
            (What::Taken(text), Ok(Answer::Done)) => self.texts.taken(text),
            (what, Ok(_)) => {
                self.ignore("the answer doesn't fit the question");
                // It wasn't refused either. So nobody knows what was done.
                self.failed(what, Why::Device(Error::Failed), false);
            }
        }
    }

    /// Something that was asked did not work, or nobody knows whether it did. `refused` if the device said clearly that
    /// nothing was done.
    fn failed(&mut self, what: What, why: Why, refused: bool) {
        // After waiting in vain there was time enough.
        let pause = if why == Why::NoAnswer {
            Millis(0)
        } else {
            PAUSE
        };
        let device = what.device();
        match what {
            What::State(device) => {
                let misses = self.line.misses.entry(device).or_default();
                *misses = misses.saturating_add(1);
                let hopes = matches!(
                    self.line.devices.get(device),
                    Presence::Here | Presence::Asking
                );
                if *misses >= MISSES && hopes {
                    self.line.lost(device);
                    // It didn't say that it went. So its numbers for texts are still good, for answers that come late.
                    if device != Device::Texts {
                        self.forget(device);
                    }
                }
            }
            What::Dial(number) => {
                if !self.calls.has_called(&number) {
                    self.problem(Action::Dial, why);
                }
            }
            What::Call(action, call) => {
                if !self.calls.came_true(action, call) {
                    self.problem(action, why);
                }
            }
            What::Send(message) => {
                self.problem(Action::SendText, why);
                let state = if refused {
                    MessageState::Failed
                } else {
                    MessageState::Unknown
                };
                self.text_is(message, state);
            }
            What::Taken(_) | What::Alarm => {}
        }
        if let Some(device) = device
            && self.line.connected
            && !self.line.absent.contains(&device)
        {
            let at = self.now.plus(pause);
            let again = self.line.again.entry(device).or_insert(at);
            *again = at.min(*again);
        }
    }

    pub(crate) fn reported(&mut self, report: Report) {
        match report {
            Report::Here(device) => {
                self.line.devices.set(device, Presence::Asking);
                self.line.absent.remove(&device);
                self.line.misses.remove(&device);
                // A question from before this moment may never be answered.
                let old = What::State(device);
                self.line.open.retain(|_, open| open.what != old);
                self.ask_state(device);
            }
            Report::Gone(device) => {
                self.line.were_here.insert(device);
                self.absent(device);
            }
            Report::Call(call) => self.call_is(call),
            Report::Texts(TextsReport::Received(text)) => self.text_came(text),
            Report::Texts(TextsReport::Delivered { text }) => {
                self.text_went(text, MessageState::Delivered);
            }
            Report::Texts(TextsReport::Failed { text }) => {
                self.text_went(text, MessageState::Failed);
            }
            // These hold all there is to know, so they are as good as an answer.
            Report::Battery(battery) => {
                self.line.here(Device::Battery);
                self.battery_is(battery);
            }
            Report::Network(network) => {
                self.line.here(Device::Network);
                self.network = Some(network);
            }
            Report::ClockSet(clock) => {
                self.line.here(Device::Time);
                self.clock = Some((clock, self.now));
            }
            // What is due happens after every event.
            Report::WakeUp => self.line.alarm = Alarm::default(),
        }
    }

    pub(crate) fn hang_up_request(&mut self, call: CallId) {
        let what = What::Call(Action::HangUp, call);
        if self.line.connected && !self.line.is_open(&what) {
            self.ask(Request::Calls(CallsRequest::HangUp { call }), what);
        }
    }

    pub(crate) fn taken_request(&mut self, message: MessageId, text: device_api::TextId) {
        let what = What::Taken(message);
        if !self.line.is_open(&what) {
            self.ask(Request::Texts(TextsRequest::Taken { text }), what);
        }
    }

    /// It is sent once more, so what became of it the first time doesn't matter any longer.
    pub(crate) fn forget_late(&mut self, message: MessageId) {
        self.line.late.retain(|_, late| *late != message);
    }

    /// Everything whose time has come.
    pub(crate) fn run_due(&mut self) {
        let now = self.now;
        let due = |until: Option<Millis>| until.is_some_and(|until| until <= now);
        let late: Vec<u64> = self
            .line
            .open
            .iter()
            .filter(|(_, open)| due(open.until))
            .map(|(id, _)| *id)
            .collect();
        for id in late {
            if let Some(open) = self.line.open.remove(&id) {
                if let What::Send(message) = open.what {
                    self.line.late.insert(id, message);
                }
                self.failed(open.what, Why::NoAnswer, false);
            }
        }
        for device in Device::ALL {
            if due(self.line.again.get(&device).copied()) {
                self.ask_state(device);
            }
        }
        if due(self.texts.retry) {
            self.store_again();
        }
    }

    /// When something happens next by itself: giving up, trying again, or something on the screen that counts.
    fn next_due(&self) -> Option<Millis> {
        let minute = self.clock.map(|(clock, set)| {
            let passed = clock.plus(self.now.since(set)).utc_ms().rem_euclid(60_000);
            let left = 60_000 - u64::try_from(passed).unwrap_or(0);
            self.now.plus(Millis(left))
        });
        let on_screen = minute.into_iter().chain(self.calls.next_second(self.now));
        let open = self.line.open.values().filter_map(|open| open.until);
        open.chain(self.line.again.values().copied())
            .chain(self.texts.retry)
            .chain(on_screen.filter(|_| self.on))
            // What is due was done already. Only at the end of all time it can be due still.
            .filter(|due| *due > self.now)
            .min()
    }

    pub(crate) fn set_alarm(&mut self) {
        let at = self.next_due();
        if self.line.connected && at != self.line.alarm.at {
            // It replaces older ones, which may never be answered.
            self.line.open.retain(|_, open| open.what != What::Alarm);
            self.ask(Request::WakeAt { at }, What::Alarm);
            self.line.alarm = Alarm {
                at,
                id: self.last_id,
                sure: false,
            };
        }
    }

    /// Whether the alarm isn't confirmed. If it got lost, the phone would never hear that time passes. So this is the
    /// one thing that needs another clock: the shell then sends [`Event::Nudge`](crate::Event::Nudge) after about a second.
    pub fn wants_nudge(&self) -> bool {
        self.line.connected && self.line.alarm.at.is_some() && !self.line.alarm.sure
    }

    pub(crate) fn nudge(&mut self) {
        if self.wants_nudge() {
            // As if it was never set, so it is set again.
            self.line.alarm = Alarm::default();
        }
    }
}
