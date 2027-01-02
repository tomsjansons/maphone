//! Made-up snapshots, and a screen that shows them.
#![allow(dead_code)] // Not each test file uses all.
use device_api::*;
use phone_api::*;
use screen_program::{Event, Program, Reply};
use sim_api::{Node, ScreenCommand, ScreenDone, ScreenProblem, Target};
use test_screen::TestScreen;
use ui::{Role, Screen, Ui};

pub const ANNA: &str = "+99900000001";
pub const MUM: &str = "+99900000002";
pub const DAD: &str = "+99900000003";

pub fn number(number: &str) -> PhoneNumber {
    PhoneNumber::new(number).unwrap()
}

pub fn who(name: &str, n: &str) -> Who {
    let name = Some(name.into());
    Who {
        name,
        number: Some(number(n)),
    }
}

/// A phone where all is well and nothing happens.
pub fn quiet() -> Snapshot {
    let people = [
        ("Anna", ANNA),
        ("Dad", DAD),
        ("Jānis", "+99900000004"),
        ("Mum", MUM),
        ("Work", "+99900000005"),
    ];
    let contacts = people.map(|(name, n)| Contact {
        name: name.into(),
        number: number(n),
    });
    Snapshot {
        clock: Some(time(9, 30)),
        battery: Some(Battery {
            level: Percent::new(80).unwrap(),
            charging: false,
        }),
        network: Some(Network::On {
            kind: NetworkKind::G4,
            strength: Percent::new(75).unwrap(),
        }),
        devices: Devices::all(Presence::Here),
        contacts: contacts.into(),
        ..Snapshot::starting()
    }
}

pub fn time(hour: u8, minute: u8) -> DateTime {
    DateTime {
        year: 2027,
        month: 1,
        day: 4,
        hour,
        minute,
        second: 0,
    }
}

pub fn call(id: u64, name: &str, n: &str, state: ShownState) -> ShownCall {
    let out = matches!(state, ShownState::Starting | ShownState::RingingThere);
    ShownCall {
        id: CallId(id),
        who: who(name, n),
        direction: if out { Direction::Out } else { Direction::In },
        state,
    }
}

pub fn calling(calls: impl Into<Vec<ShownCall>>) -> Snapshot {
    Snapshot {
        calls: calls.into(),
        ..quiet()
    }
}

/// Anna and the phone talk, and Mum waits.
pub fn two_calls() -> Snapshot {
    calling([
        call(1, "Anna", ANNA, ShownState::Active { seconds: 75 }),
        call(2, "Mum", MUM, ShownState::RingingHere),
    ])
}

pub fn ended(reason: Option<EndReason>, seconds: Option<u64>) -> Snapshot {
    let ended = EndedCall {
        id: CallId(1),
        who: who("Mum", MUM),
        direction: Direction::In,
        reason,
        seconds,
    };
    Snapshot {
        last_ended: Some(ended),
        ..quiet()
    }
}

pub fn message(id: u64, body: &str, state: MessageState) -> Message {
    Message {
        id: MessageId(id),
        body: body.into(),
        time: Some(time(9, 20 + u8::try_from(id).unwrap())),
        state,
    }
}

pub fn texts(messages: impl Into<Vec<Message>>) -> Snapshot {
    let dad = Thread {
        with: Sender::Number(number(DAD)),
        name: Some("Dad".into()),
        unread: 1,
        messages: messages.into(),
        has_more: false,
    };
    Snapshot {
        threads: vec![dad],
        ..quiet()
    }
}

pub fn some_texts() -> Snapshot {
    texts([
        message(1, "Kad būsi mājās?", MessageState::Received),
        message(
            2,
            "Pēc stundas. Vai vajag kaut ko no veikala?",
            MessageState::Delivered,
        ),
        message(
            3,
            "Maizi un pienu, lūdzu, un ja ir, tad arī sieru.",
            MessageState::Received,
        ),
        message(4, "Labi", MessageState::Failed),
    ])
}

/// What the tests do with a screen. All of it is what `sim` can do.
pub struct Test(pub Program<TestScreen>);

impl Test {
    pub fn new(shown: Snapshot) -> Self {
        Self::on(Screen::A30, shown)
    }

    pub fn on(screen: Screen, shown: Snapshot) -> Self {
        let mut test = Self(Program::new(Ui::new(), TestScreen::default(), screen));
        assert_eq!(test.show(shown), []);
        test
    }

    /// The phone shows something new.
    pub fn show(&mut self, shown: Snapshot) -> Vec<Ask> {
        self.0.step(Event::Reported(shown))
    }

    pub fn answer(&mut self, request: Ask, answer: Result<(), Refused>) {
        assert_eq!(self.0.step(Event::Answered { request, answer }), []);
    }

    pub fn command(
        &mut self,
        command: ScreenCommand,
    ) -> Result<(ScreenDone, Vec<Ask>), ScreenProblem> {
        match self.0.command(command) {
            (Reply::Say(done), outcome) => done.map(|done| (done, outcome.requests)),
            (Reply::Write { .. }, _) => panic!("no picture was asked for"),
        }
    }

    pub fn tap(&mut self, label: &str) -> Vec<Ask> {
        let tap = ScreenCommand::Tap(Target::Label(label.into()));
        self.command(tap).unwrap_or_else(|why| panic!("{why}")).1
    }

    pub fn type_text(&mut self, text: &str) {
        let text = ScreenCommand::Type { text: text.into() };
        assert_eq!(self.command(text).unwrap().1, []);
    }

    pub fn press(&mut self, key: sim_api::Key) -> Vec<Ask> {
        self.command(ScreenCommand::Press(key)).unwrap().1
    }

    /// All labels, in their order.
    pub fn labels(&self) -> Vec<String> {
        let tree = self.0.frame().tree(false);
        let nodes = tree.nodes().into_iter().map(|(_, node)| &node.label);
        nodes.filter(|label| !label.is_empty()).cloned().collect()
    }

    pub fn has(&self, label: &str) -> bool {
        self.labels().iter().any(|one| one == label)
    }

    /// Fails unless all of these are there.
    pub fn sees(&self, labels: &[&str]) {
        for label in labels {
            assert!(self.has(label), "no {label:?} in {:#?}", self.labels());
        }
    }

    pub fn node(&self, label: &str, role: Role) -> Node {
        let id = self.0.frame().find(label, Some(role)).unwrap();
        let tree = self.0.frame().tree(true);
        let nodes = tree.nodes();
        let (_, node) = nodes.into_iter().find(|(_, node)| node.id == id).unwrap();
        node.clone()
    }

    pub fn enabled(&self, label: &str) -> bool {
        self.node(label, Role::Button).enabled
    }
}
