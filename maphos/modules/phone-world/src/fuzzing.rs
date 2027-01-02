//! The core of the phone against the core of the world, with everything between them that can go wrong.
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::{
    Answer, CallId, CallState, Choose, Device, Millis, Order, Percent, PhoneNumber, Request,
    Sender, SentState, TextsRequest, WallTime,
};
use phone::{Effect, Event, Kept, Phone, Text, choose_ask};
use phone_api::{Ask, MessageId, MessageState, Power, Presence, Refused, ShownState, Snapshot};
use sim_api::{ClockMode, Coverage, Fault, FaultKind, FaultOn, Situation, WorldCommand, WorldDone};
use wire::chance::Bytes;
use world::{Start, World};

const SCREEN: u64 = 1;
/// The connection of the one who sends commands, and the number of its requests.
const SIM: u64 = 1_000_000;

/// Random commands to the world and wishes of the user, while messages are late, requests go wrong, the disk fails, and each side is
/// killed and started again. Asserted all the time:
/// - each side keeps to [`Order`], so never two active calls, and the phone shows at most one
/// - the same input gives the same output
/// - a text is sent only right after the phone said `Ok` to the user who wanted it, once for each time, and only when it is
///   stored. Never while the phone is off
/// - a new text that was confirmed is stored, and one that was refused is nowhere
/// - the device is told to forget a text only when it is stored, and a screen that a text is being sent too
///
/// And when the faults are gone and it is quiet:
/// - the phone shows what there is: calls with their seconds, battery, network, time, devices, what became of texts
/// - each text that reached the phone is there once
/// - every call that the user hung up has ended, and every other one can be
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let mut all = All::new(WallTime::choose(&mut bytes));
    while !bytes.is_empty() {
        all.something(&mut bytes);
    }
    all.calm_down();
    all.agree();
    all.end_calls();
}

enum ToPhone {
    Answer(u64, device_api::Answered),
    Report(device_api::Reported),
}

struct All {
    world: World,
    clock: WallTime,
    started: u64,
    phone: Phone,
    /// Gets the same as `phone`.
    again: Phone,
    /// The number of the connection, if there is one.
    link: Option<u64>,
    links: u64,
    order: Order,
    to_world: VecDeque<(u64, Request)>,
    to_phone: VecDeque<ToPhone>,
    /// What is in the data folder.
    disk: BTreeMap<MessageId, Text>,
    /// What the phone wants to store. It is safe only after the disk had its turn.
    to_store: VecDeque<(u64, Text)>,
    disk_works: bool,
    /// What the screen sees.
    seen: Snapshot,
    last_ask: u64,
    /// Requests to send a text that wait for an answer.
    sending: BTreeMap<u64, Ask>,
    /// Calls that the user has hung up. Their numbers mean something only as long as the device and the connection are there.
    hung_up: BTreeSet<CallId>,
    /// What was confirmed to the user in this step, so the phone may send it now.
    may_send: Option<(Sender, String)>,
    /// Texts that somebody sent, and that the phone must have in the end.
    coming: BTreeSet<String>,
}

impl All {
    fn new(clock: WallTime) -> Self {
        let kept = Kept::default();
        let mut all = Self {
            world: new_world(clock, 1),
            clock,
            started: 1,
            phone: Phone::new(kept.clone()),
            again: Phone::new(kept),
            link: None,
            links: 0,
            order: Order::new(),
            to_world: VecDeque::new(),
            to_phone: VecDeque::new(),
            disk: BTreeMap::new(),
            to_store: VecDeque::new(),
            disk_works: true,
            seen: Snapshot::starting(),
            last_ask: 0,
            sending: BTreeMap::new(),
            hung_up: BTreeSet::new(),
            may_send: None,
            coming: BTreeSet::new(),
        };
        all.phone(Event::ScreenCame { screen: SCREEN });
        all.connect();
        all
    }

    fn something(&mut self, bytes: &mut Bytes<'_>) {
        match bytes.below(32) {
            0 => self.disconnect(),
            1 => self.connect(),
            2 if bytes.below(3) == 0 => self.restart_phone(bytes.yes()),
            3 if bytes.below(3) == 0 => self.restart_world(),
            4 => self.disk_works = bytes.below(4) > 0,
            5 => self.phone(Event::Nudge),
            6..=11 => {
                let ask = choose_ask(bytes, &self.phone);
                self.ask(ask);
            }
            // What the user wants next goes wrong. By chance alone that is rare.
            12 | 13 => {
                let fault = |device, kind| {
                    WorldCommand::Fault(Fault {
                        on: FaultOn::Device(device),
                        kind,
                        times: Some(1),
                    })
                };
                let kinds = [FaultKind::Fails, FaultKind::Ignored, FaultKind::AnswerLost];
                let kind = *bytes.pick(&kinds).expect("there are kinds");
                self.settle();
                self.command(fault(Device::Calls, kind));
                self.command(fault(Device::Texts, kind));
                let ask = choose_ask(bytes, &self.phone);
                self.ask(ask);
                self.settle();
            }
            14..=22 => {
                self.last_ask += 1;
                let command = world::choose_command(bytes, self.last_ask, self.world.at());
                let far = self.world.at().plus(Millis::secs(3600));
                if !matches!(command, WorldCommand::TimeTo { at } if at > far) {
                    self.command(command);
                }
            }
            23 | 24 => _ = self.write(),
            25..=27 => _ = self.hear(),
            28 | 29 => _ = self.obey(),
            _ => self.settle(),
        }
    }

    fn phone(&mut self, event: Event) {
        let effects = self.phone.step(event.clone());
        let same = self.again.step(event);
        assert_eq!(effects, same, "the same input gives the same output");
        self.may_send = None;
        for effect in effects {
            match effect {
                Effect::Ask { id, request } => self.asks(id, request),
                Effect::Store { id, text } => self.to_store.push_back((id, text)),
                Effect::Show { snapshot, .. } => {
                    let active = |call: &&phone_api::ShownCall| {
                        matches!(call.state, ShownState::Active { .. })
                    };
                    assert!(
                        snapshot.calls.iter().filter(active).count() <= 1,
                        "{:?}",
                        snapshot.calls
                    );
                    self.seen = snapshot;
                }
                Effect::Reply { id, body, .. } => {
                    if let Some(ask) = self.sending.remove(&id) {
                        self.was_told(ask, body);
                    }
                }
                Effect::Ignored { .. } => {}
            }
        }
    }

    /// The answer to somebody who wants to send a text.
    fn was_told(&mut self, ask: Ask, answer: Result<(), Refused>) {
        match (ask, answer) {
            (Ask::SendText { to, body }, Ok(())) => {
                let stored = self.disk.values().any(|text| text.body == body);
                assert!(stored, "{body} was confirmed, but isn't stored");
                self.may_send = Some((Sender::Number(to), body));
            }
            (Ask::SendAgain { message }, Ok(())) => {
                let text = self.disk.get(&message).expect("it is stored");
                self.may_send = Some((text.with.clone(), text.body.clone()));
            }
            (Ask::SendText { body, .. }, Err(Refused::NotStored)) => {
                let shown = self.phone.snapshot().threads;
                let mut shown = shown.iter().flat_map(|thread| &thread.messages);
                let there = self.disk.values().any(|text| text.body == body)
                    || shown.any(|message| message.body == body);
                assert!(!there, "{body} was refused, but is there");
            }
            _ => {}
        }
    }

    fn asks(&mut self, id: u64, request: Request) {
        assert!(self.link.is_some(), "{request:?} without a connection");
        assert_eq!(self.order.asked(id, &request), Ok(()));
        match &request {
            Request::Texts(TextsRequest::Send { to, body }) => {
                let text = (Sender::Number(to.clone()), body.clone());
                let same = |kept: &Text| kept.with == text.0 && kept.body == text.1;
                assert!(self.disk.values().any(same), "not stored");
                assert_eq!(self.may_send.take(), Some(text), "nobody wanted it");
                assert_eq!(self.phone.snapshot().power, Power::On, "it is off");
            }
            Request::Texts(TextsRequest::Taken { text }) => {
                let device = phone::DeviceText {
                    started: self.started,
                    id: *text,
                };
                let same = |text: &Text| {
                    text.state == MessageState::Received && text.device == Some(device)
                };
                assert!(self.disk.values().any(same), "{text:?} isn't stored");
            }
            _ => {}
        }
        self.to_world.push_back((id, request));
    }

    fn ask(&mut self, ask: Ask) {
        self.last_ask += 1;
        if matches!(ask, Ask::SendText { .. } | Ask::SendAgain { .. }) {
            self.sending.insert(self.last_ask, ask.clone());
        }
        if let Ask::HangUp { call } = ask
            && self.seen.calls.iter().any(|shown| shown.id == call)
        {
            self.hung_up.insert(call);
        }
        self.phone(Event::Asked {
            screen: SCREEN,
            id: self.last_ask,
            ask,
        });
    }

    fn world(&mut self, event: world::Event) -> Option<WorldDone> {
        let mut done = None;
        for effect in self.world.step(event) {
            match effect {
                world::Effect::Answer { link, id, body } if Some(link) == self.link => {
                    assert_eq!(self.order.answered(id, &body), Ok(()));
                    self.to_phone.push_back(ToPhone::Answer(id, body));
                }
                world::Effect::Report { link, body } if Some(link) == self.link => {
                    assert_eq!(self.order.reported(&body), Ok(()));
                    self.to_phone.push_back(ToPhone::Report(body));
                }
                world::Effect::Reply { body, .. } => done = body.ok(),
                _ => {}
            }
        }
        done
    }

    fn command(&mut self, command: WorldCommand) -> Option<WorldDone> {
        let text = match &command {
            WorldCommand::TextFrom { body, .. } => Some(body.clone()),
            _ => None,
        };
        let done = self.world(world::Event::Command {
            link: SIM,
            id: 0,
            command,
        });
        if let Some(text) = text.filter(|_| done.is_some()) {
            self.coming.insert(text);
        }
        if let Some(WorldDone::Device {
            device: Device::Calls,
            here: false,
        }) = done
        {
            self.hung_up.clear();
        }
        done
    }

    /// The world handles one request.
    fn obey(&mut self) -> bool {
        let Some((id, request)) = self.to_world.pop_front() else {
            return false;
        };
        if let Some(link) = self.link {
            self.world(world::Event::Asked { link, id, request });
        }
        true
    }

    /// The phone handles one message.
    fn hear(&mut self) -> bool {
        let Some(message) = self.to_phone.pop_front() else {
            return false;
        };
        self.phone(match message {
            ToPhone::Answer(id, body) => Event::Answered { id, body },
            ToPhone::Report(body) => Event::Reported { body },
        });
        true
    }

    /// The disk stores one text.
    fn write(&mut self) -> bool {
        let Some((id, text)) = self.to_store.pop_front() else {
            return false;
        };
        let ok = self.disk_works;
        if ok {
            self.disk.insert(text.id, text);
        }
        self.phone(Event::Stored { id, ok });
        true
    }

    /// Everything that is on its way arrives.
    fn settle(&mut self) {
        for _ in 0..5_000 {
            if !(self.write() || self.obey() || self.hear()) {
                return;
            }
        }
        panic!("it never gets quiet");
    }

    fn disconnect(&mut self) {
        if let Some(link) = self.link.take() {
            self.world(world::Event::PhoneLeft { link });
            self.to_phone.clear();
            self.to_world.clear();
            self.hung_up.clear();
            self.phone(Event::DevicesLeft);
        }
    }

    fn connect(&mut self) {
        if self.link.is_none() {
            self.links += 1;
            self.link = Some(self.links);
            self.order = Order::new();
            self.world(world::Event::PhoneCame { link: self.links });
            self.phone(Event::DevicesCame);
        }
    }

    /// Killed, perhaps just after it had written something and before it knew.
    fn restart_phone(&mut self, written: bool) {
        if written && let Some((_, text)) = self.to_store.pop_front() {
            self.disk.insert(text.id, text);
        }
        if let Some(link) = self.link.take() {
            self.world(world::Event::PhoneLeft { link });
        }
        self.to_phone.clear();
        self.to_world.clear();
        self.to_store.clear();
        self.sending.clear();
        self.hung_up.clear();
        let kept = Kept {
            texts: self.disk.values().cloned().collect(),
            ..Kept::default()
        };
        self.phone = Phone::new(kept.clone());
        self.again = Phone::new(kept);
        self.phone(Event::ScreenCame { screen: SCREEN });
        self.connect();
    }

    fn restart_world(&mut self) {
        self.disconnect();
        self.started += 1;
        self.world = new_world(self.clock, self.started);
        // What the phone hasn't got by now is lost with the old one.
        self.coming.clear();
        self.connect();
    }

    fn situation(&mut self) -> Situation {
        match self.command(WorldCommand::Situation) {
            Some(WorldDone::Situation(situation)) => situation,
            other => panic!("{other:?}"),
        }
    }

    /// Time passes, and everything gets quiet each time it stops.
    fn pass(&mut self, time: Millis) {
        let target = self.world.at().plus(time);
        for _ in 0..5_000 {
            self.settle();
            // A second of the laptop's clock passes too.
            self.phone(Event::Nudge);
            self.settle();
            if self.world.at() >= target {
                return;
            }
            let to = WorldCommand::TimeTo { at: target };
            self.command(to).expect("time goes on");
        }
        panic!("time stands still");
    }

    /// No faults any more, and enough time to get over them.
    fn calm_down(&mut self) {
        self.command(WorldCommand::NoFaults);
        self.disk_works = true;
        self.connect();
        self.settle();
        self.pass(Millis::secs(40));
    }

    fn agree(&mut self) {
        let world = self.situation();
        let phone = self.seen.clone();
        for device in Device::ALL {
            let here = phone.devices.get(device) == Presence::Here;
            let missing = world.missing.contains(&device);
            assert_ne!(here, missing, "{device}: {:?}", phone.devices);
        }
        let there = |device| !world.missing.contains(&device);
        assert_eq!(
            phone.battery,
            there(Device::Battery).then_some(world.battery)
        );
        if phone.power == Power::Off {
            assert_eq!(world.calls, [], "a phone that is off has no calls");
            return;
        }
        let empty = phone
            .battery
            .is_some_and(|battery| battery.level == Percent::ZERO && !battery.charging);
        assert!(!empty, "it is on with an empty battery");
        assert_eq!(
            phone.network,
            there(Device::Network).then_some(world.network)
        );
        let mut clock = world.clock.local();
        clock.second = 0;
        assert_eq!(phone.clock, there(Device::Time).then_some(clock));

        let real = world.calls.iter().map(|live| {
            let seconds = |since| world.at.since(since).whole_secs();
            let state = match live.call.state {
                CallState::Starting => ShownState::Starting,
                CallState::RingingThere => ShownState::RingingThere,
                CallState::RingingHere => ShownState::RingingHere,
                CallState::Active { since } => ShownState::Active {
                    seconds: seconds(since),
                },
                CallState::OnHold { since } => ShownState::OnHold {
                    seconds: seconds(since),
                },
                CallState::Ended { .. } => panic!("it has ended"),
            };
            let call = &live.call;
            (call.id, call.direction, call.number.clone(), state)
        });
        let shown = phone.calls.iter().cloned();
        let shown = shown.map(|call| (call.id, call.direction, call.who.number, call.state));
        assert_eq!(shown.collect::<Vec<_>>(), real.collect::<Vec<_>>());
        self.hung_up_is_over(&world);
        if there(Device::Texts) {
            self.texts_agree(world.texts_waiting);
        }
    }

    /// The user pressed once, and the phone had time enough to try again.
    fn hung_up_is_over(&self, world: &Situation) {
        for live in &world.calls {
            let id = live.call.id;
            assert!(!self.hung_up.contains(&id), "{id} was hung up, and goes on");
        }
    }

    fn texts_agree(&mut self, on_their_way: u32) {
        // Another phone asks the device what it knows.
        let link = SIM;
        self.world.step(world::Event::PhoneCame { link });
        let request = Request::state_of(Device::Texts);
        let asked = world::Event::Asked {
            link,
            id: 1,
            request,
        };
        let Some(world::Effect::Answer { body, .. }) = self.world.step(asked).pop() else {
            panic!("no answer");
        };
        let Ok(Answer::Texts(state)) = body.result else {
            panic!("{body:?}");
        };
        assert_eq!(state.waiting, [], "they aren't taken");
        for text in state.sent {
            let device = phone::DeviceText {
                started: self.started,
                id: text.id,
            };
            let state = match text.state {
                SentState::OnItsWay => MessageState::Sent,
                SentState::Delivered => MessageState::Delivered,
                SentState::Failed => MessageState::Failed,
            };
            // If its answer was lost, the phone can't know which one it is.
            let mut same = self
                .disk
                .values()
                .filter(|text| text.device == Some(device) && text.state != MessageState::Received);
            assert!(same.all(|text| text.state == state), "{device:?} {state:?}");
        }
        let mut came = BTreeMap::<&str, u32>::new();
        for text in self.disk.values() {
            if text.state == MessageState::Received {
                *came.entry(&text.body).or_default() += 1;
            }
        }
        for body in &self.coming {
            let times = came.get(body.as_str()).copied().unwrap_or(0);
            assert!(times <= 1, "{body} came {times} times");
            assert!(times == 1 || on_their_way > 0, "{body} is lost");
        }
    }

    /// The user can end every call that there is.
    fn end_calls(&mut self) {
        for call in self.seen.calls.clone() {
            self.ask(Ask::HangUp { call: call.id });
        }
        self.settle();
        assert_eq!(self.seen.calls, []);
        assert_eq!(self.situation().calls, []);
        // And it can call somebody then.
        let works = self.seen.power == Power::On && self.seen.devices.calls == Presence::Here;
        if works
            && self
                .command(WorldCommand::Network(Coverage::Good))
                .is_some()
        {
            let number = PhoneNumber::new("112").expect("a number");
            self.ask(Ask::Dial {
                number: number.clone(),
            });
            self.pass(Millis::secs(3));
            let call = self.seen.calls.first().expect("a call");
            assert_eq!(call.who.to_string(), number.to_string());
            assert_eq!(call.state, ShownState::Active { seconds: 1 });
        }
    }
}

fn new_world(clock: WallTime, started: u64) -> World {
    World::new(Start {
        mode: ClockMode::Manual,
        clock,
        started,
    })
}
