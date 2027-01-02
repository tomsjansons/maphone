//! Texts: keeping them, sending them, and taking those that came.
//!
//! A text is stored before anything else is done with it: before it is sent, before a screen is told that it is being sent, and
//! before the device is told that it may forget it.
use crate::devices::What;
use crate::{Effect, PAUSE, Phone, Screen};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{
    Device, IncomingText, MAX_TEXT, Millis, PhoneNumber, Request, Sender, SentState, TextId,
    TextsRequest, TextsState, WallTime,
};
use phone_api::{Action, MessageId, MessageState, Refused, Why};
use serde::{Deserialize, Serialize};

/// A text, as it is kept in the data folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    /// Its number with the phone. Later ones have higher ones.
    pub id: MessageId,
    /// The other side.
    pub with: Sender,
    /// What it says.
    pub body: String,
    /// When it was sent.
    pub time: Option<WallTime>,
    /// How far it is.
    pub state: MessageState,
    /// Whether the user has seen it. Only for those that came.
    pub read: bool,
    /// What the device calls it.
    pub device: Option<DeviceText>,
}

/// The number of a text with the device. Both parts are needed, as a device that starts anew counts anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceText {
    /// From [`TextsState::started`].
    pub started: u64,
    /// The number.
    pub id: TextId,
}

/// A request of a screen that waits for its answer.
type Asker = (Screen, u64);

/// What to do once something is stored.
#[derive(Clone, Debug)]
struct Then {
    message: MessageId,
    send: bool,
    reply: Option<Asker>,
}

#[derive(Clone, Debug)]
pub(crate) struct Texts {
    pub all: BTreeMap<MessageId, Text>,
    last: u64,
    /// Where to find those that the device talks about. `true` for those that came in.
    by_device: BTreeMap<(bool, DeviceText), MessageId>,
    /// From the device. `None` until it has told its state: until then nobody knows which texts its numbers mean.
    started: Option<u64>,
    /// Those that the device still keeps, because it wasn't told that they are stored.
    to_take: BTreeMap<MessageId, TextId>,
    storing: BTreeMap<u64, Then>,
    /// What isn't safe yet, and the last try to store it.
    unsafe_yet: BTreeMap<MessageId, u64>,
    /// When to try again to store those.
    pub retry: Option<Millis>,
}

fn came_in(text: &Text) -> bool {
    text.state == MessageState::Received
}

impl Texts {
    pub fn new(kept: Vec<Text>, last: u64) -> Self {
        let mut texts = Self {
            all: BTreeMap::new(),
            last,
            by_device: BTreeMap::new(),
            started: None,
            to_take: BTreeMap::new(),
            storing: BTreeMap::new(),
            unsafe_yet: BTreeMap::new(),
            retry: None,
        };
        for mut text in kept {
            if text.state == MessageState::Sending {
                // The phone was stopped in the middle of it.
                text.state = MessageState::Unknown;
            }
            texts.last = texts.last.max(text.id.0);
            if let Some(device) = text.device {
                texts.by_device.insert((came_in(&text), device), text.id);
            }
            texts.all.insert(text.id, text);
        }
        texts
    }

    pub fn lose_device(&mut self) {
        self.started = None;
        self.to_take.clear();
    }

    pub fn taken(&mut self, message: MessageId) {
        self.to_take.remove(&message);
    }

    fn device_text(&self, id: TextId) -> Option<DeviceText> {
        self.started.map(|started| DeviceText { started, id })
    }

    fn new_id(&mut self) -> MessageId {
        self.last = self.last.saturating_add(1);
        MessageId(self.last)
    }
}

impl Phone {
    fn store(&mut self, message: MessageId, send: bool, reply: Option<Asker>) {
        let Some(text) = self.texts.all.get(&message).cloned() else {
            return;
        };
        let id = self.new_id();
        self.texts.unsafe_yet.insert(message, id);
        let then = Then {
            message,
            send,
            reply,
        };
        self.texts.storing.insert(id, then);
        self.out.push(Effect::Store { id, text });
    }

    pub(crate) fn stored(&mut self, id: u64, ok: bool) {
        let Some(then) = self.texts.storing.remove(&id) else {
            return self.ignore("nobody waits for this to be stored");
        };
        if let Some((screen, id)) = then.reply {
            let body = Ok(());
            self.out.push(Effect::Reply { screen, id, body });
        }
        if ok {
            if self.texts.unsafe_yet.get(&then.message) == Some(&id) {
                self.texts.unsafe_yet.remove(&then.message);
            }
            self.take(then.message);
            if then.send {
                self.send(then.message);
            }
        } else {
            self.problem(Action::Store, Why::Disk);
            self.texts.retry.get_or_insert(self.now.plus(PAUSE));
            if then.send
                && let Some(text) = self.texts.all.get_mut(&then.message)
            {
                // If it can't be kept, it isn't sent: after a restart nobody would know of it.
                text.state = MessageState::Failed;
            }
        }
    }

    pub(crate) fn store_again(&mut self) {
        self.texts.retry = None;
        for message in self.texts.unsafe_yet.keys().copied().collect::<Vec<_>>() {
            self.store(message, false, None);
        }
    }

    /// The device layer is back, and with it the time.
    pub(crate) fn texts_came_back(&mut self) {
        let left = !self.texts.unsafe_yet.is_empty();
        self.texts.retry = left.then(|| self.now.plus(PAUSE));
    }

    pub(crate) fn send_text(
        &mut self,
        to: PhoneNumber,
        body: String,
        asker: Asker,
    ) -> Result<(), Refused> {
        if body.is_empty() || body.chars().nth(MAX_TEXT).is_some() {
            return Err(Refused::BadText);
        }
        self.can_send()?;
        let id = self.texts.new_id();
        let text = Text {
            id,
            with: Sender::Number(to),
            body,
            time: self.time_of_day(),
            state: MessageState::Sending,
            read: true,
            device: None,
        };
        self.texts.all.insert(id, text);
        self.store(id, true, Some(asker));
        Ok(())
    }

    pub(crate) fn send_again(&mut self, id: MessageId, asker: Asker) -> Result<(), Refused> {
        let time = self.time_of_day();
        let text = self.texts.all.get_mut(&id).ok_or(Refused::Unknown)?;
        if !matches!(text.state, MessageState::Failed | MessageState::Unknown) {
            return Err(Refused::NotNow);
        }
        if !self.line.is_here(Device::Texts) {
            return Err(Refused::NoDevice(Device::Texts));
        }
        text.state = MessageState::Sending;
        text.time = time;
        if let Some(old) = text.device.take() {
            self.texts.by_device.remove(&(false, old));
        }
        self.store(id, true, Some(asker));
        Ok(())
    }

    fn can_send(&self) -> Result<(), Refused> {
        if self.line.is_here(Device::Texts) {
            Ok(())
        } else {
            Err(Refused::NoDevice(Device::Texts))
        }
    }

    fn time_of_day(&self) -> Option<WallTime> {
        self.clock
            .map(|(clock, set)| clock.plus(self.now.since(set)))
    }

    /// It is stored, so it can go.
    fn send(&mut self, id: MessageId) {
        let Some(Text {
            with: Sender::Number(to),
            body,
            ..
        }) = self.texts.all.get(&id).cloned()
        else {
            return;
        };
        if self.can_send().is_err() {
            self.problem(Action::SendText, Why::Gone);
            return self.text_is(id, MessageState::Failed);
        }
        let request = TextsRequest::Send { to, body };
        self.ask(Request::Texts(request), What::Send(id));
    }

    /// One that was sent is this far now.
    pub(crate) fn text_is(&mut self, id: MessageId, state: MessageState) {
        if let Some(text) = self.texts.all.get_mut(&id)
            && text.state != state
        {
            text.state = state;
            self.store(id, false, None);
        }
    }

    pub(crate) fn text_sent(&mut self, id: MessageId, device: TextId) {
        let device = self.texts.device_text(device);
        if let Some(text) = self.texts.all.get_mut(&id) {
            text.device = device;
        }
        if let Some(device) = device {
            self.texts.by_device.insert((false, device), id);
        }
        self.text_is(id, MessageState::Sent);
    }

    /// The device says what became of one that was sent.
    pub(crate) fn text_went(&mut self, id: TextId, state: MessageState) {
        let device = self.texts.device_text(id);
        let known = device.and_then(|device| self.texts.by_device.get(&(false, device)));
        match known.copied() {
            Some(message) => self.text_is(message, state),
            None => self.ignore("this text isn't known"),
        }
    }

    pub(crate) fn all_texts(&mut self, state: TextsState) {
        // What it doesn't keep any more, it needn't be told about.
        self.texts.lose_device();
        self.texts.started = Some(state.started);
        for text in state.sent {
            match text.state {
                // That is how it began, so it is nothing new.
                SentState::OnItsWay => {}
                SentState::Delivered => self.text_went(text.id, MessageState::Delivered),
                SentState::Failed => self.text_went(text.id, MessageState::Failed),
            }
        }
        for text in state.waiting {
            self.text_came(text);
        }
    }

    pub(crate) fn text_came(&mut self, text: IncomingText) {
        if !self.on {
            return self.ignore("the phone is off: the text stays with the device");
        }
        let Some(device) = self.texts.device_text(text.id) else {
            return self.ignore("the text comes again with the whole state");
        };
        let known = self.texts.by_device.get(&(true, device)).copied();
        let message = known.unwrap_or_else(|| self.texts.new_id());
        self.texts.to_take.insert(message, text.id);
        if known.is_some() {
            return self.take(message);
        }
        let new = Text {
            id: message,
            with: match text.from {
                Sender::Name(name) => Sender::Name(crate::show::short(&name)),
                number => number,
            },
            // A device that keeps to the rules sends no longer ones.
            body: text.body.chars().take(MAX_TEXT).collect(),
            time: Some(text.sent),
            state: MessageState::Received,
            read: false,
            device: Some(device),
        };
        self.texts.by_device.insert((true, device), message);
        self.texts.all.insert(message, new);
        self.store(message, false, None);
    }

    /// Lets the device forget it, if it is safe here.
    fn take(&mut self, message: MessageId) {
        if let Some(text) = self.texts.to_take.get(&message)
            && !self.texts.unsafe_yet.contains_key(&message)
        {
            self.taken_request(message, *text);
        }
    }

    /// `true` if there was nothing to do. Otherwise the answer comes when it is stored.
    pub(crate) fn mark_read(&mut self, with: &Sender, asker: Asker) -> Result<bool, Refused> {
        let mut thread = self
            .texts
            .all
            .values_mut()
            .filter(|text| text.with == *with);
        let mut known = false;
        let mut unread = Vec::new();
        for text in &mut thread {
            known = true;
            if !text.read {
                text.read = true;
                unread.push(text.id);
            }
        }
        if !known {
            return Err(Refused::Unknown);
        }
        let Some(last) = unread.pop() else {
            return Ok(true);
        };
        for message in unread {
            self.store(message, false, None);
        }
        self.store(last, false, Some(asker));
        Ok(false)
    }
}
