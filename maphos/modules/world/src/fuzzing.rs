//! What must hold whatever the phones and the commands do.
use crate::*;
use alloc::string::String;
use device_api::{
    Choose, IncomingText, Order, PhoneNumber, RequestKind, TextsReport, TextsRequest,
};
use sim_api::{Coverage, Fault, FaultOn, OtherSide, SetClock, Who};
use wire::chance::Bytes;

const PHONES: Link = 2;

/// Random requests, commands and losses. Asserted after every step:
/// - each connection keeps to [`Order`], so never two active calls, and only reports in an allowed order
/// - the same events again give the same effects
/// - nothing that is due is left behind
/// - every call can be ended
/// - a text that was accepted reaches the phone or still waits, and those from one person come in their order
/// - each watcher is told of each command that was carried out, and of no other
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let start = Start {
        mode: if bytes.below(4) == 0 {
            ClockMode::Real
        } else {
            ClockMode::Manual
        },
        clock: WallTime::choose(&mut bytes),
        started: 1,
    };
    let (mut world, mut again) = (World::new(start), World::new(start));
    let mut orders: BTreeMap<Link, Order> = BTreeMap::new();
    let mut texts = Accepted::default();
    let mut id = 0;
    while !bytes.is_empty() {
        id += 1;
        let event = choose_event(&mut bytes, id, world.at);
        let effects = world.step(event.clone());
        assert_eq!(
            effects,
            again.step(event.clone()),
            "the same input gives the same output"
        );
        follow(&mut orders, &event, &effects);
        texts.follow(&event, &effects, &world);
        watched(&event, &effects, &world);
        assert!(
            world.due().is_none_or(|due| due > world.at),
            "{:?} {:?}",
            world.due(),
            world.at
        );
        if let Some(tick) = world.next_tick() {
            let laptop = world.at.since(world.skipped);
            assert!(tick >= laptop && tick <= laptop.plus(LONGEST_WAIT));
            assert!(world.next_due().is_none_or(|due| tick <= due));
        }
        if let Event::Command { link, id, .. } = event {
            let replies = effects.iter().filter(
                |e| matches!(e, Effect::Reply { link: l, id: i, .. } if (*l, *i) == (link, id)),
            );
            assert_eq!(replies.count(), 1, "a command gets one reply");
        }
        if !world.calls.all().is_empty() {
            end_all(world.clone(), orders.clone(), id);
        }
    }
    texts.all_arrive(world, id);
}

/// Each watcher is told once what a command did, if it did something.
fn watched(event: &Event, effects: &[Effect], world: &World) {
    let told: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Show {
                link,
                body: WorldReport::Did { command, .. },
            } => Some((*link, command)),
            _ => None,
        })
        .collect();
    let done = effects
        .iter()
        .any(|effect| matches!(effect, Effect::Reply { body: Ok(_), .. }));
    let expected: Vec<_> = match event {
        Event::Command { command, .. } if done && command.changes_something() => {
            world.watchers.iter().map(|link| (*link, command)).collect()
        }
        _ => Vec::new(),
    };
    assert_eq!(told, expected);
}

/// The texts that `text_from` has accepted and that haven't reached the phone, from the oldest. Each body is another one.
#[derive(Default)]
struct Accepted(Vec<(PhoneNumber, String)>);

impl Accepted {
    fn follow(&mut self, event: &Event, effects: &[Effect], world: &World) {
        if let Event::Command {
            command: WorldCommand::TextFrom { who, body },
            ..
        } = event
            && effects
                .iter()
                .any(|effect| matches!(effect, Effect::Reply { body: Ok(_), .. }))
        {
            let from = people::number_of(who).expect("it was accepted");
            self.0
                .push((from.expect("it can't be hidden"), body.clone()));
        }
        let (coming, waiting) = world.texts.on_both_sides();
        for body in waiting {
            self.arrived(body);
        }
        for (_, body) in &self.0 {
            assert!(coming.contains(&body.as_str()), "{body:?} is lost");
        }
    }

    fn arrived(&mut self, body: &str) {
        let Some(place) = self.0.iter().position(|(_, text)| text == body) else {
            return;
        };
        let (from, _) = self.0.remove(place);
        let older = self.0.iter().take(place).find(|(who, _)| *who == from);
        assert_eq!(older, None, "{body:?} overtakes it");
    }

    /// When all is well again, and the phone takes what comes, everything arrives.
    fn all_arrive(mut self, mut world: World, mut id: u64) {
        let link = PHONES + 1;
        let command = |command| Event::Command {
            link: 9,
            id: 0,
            command,
        };
        world.step(command(WorldCommand::NoFaults));
        for device in [Device::Texts, Device::Calls] {
            world.step(command(WorldCommand::Device { device, here: true }));
        }
        world.step(command(WorldCommand::Network(Coverage::Good)));
        world.step(Event::PhoneCame { link });
        // At most 100 are on their way, and as many in the memory. Each turn lets at least one second pass.
        for _ in 0..10 {
            if self.0.is_empty() {
                return;
            }
            id += 1;
            let request = Request::state_of(Device::Texts);
            let mut effects = world.step(Event::Asked { link, id, request });
            let waiting = match effects.pop() {
                Some(Effect::Answer {
                    body:
                        Answered {
                            result: Ok(Answer::Texts(state)),
                            ..
                        },
                    ..
                }) => state.waiting,
                other => panic!("a new phone finds the texts: {other:?}"),
            };
            for text in waiting {
                self.arrived(&text.body);
                id += 1;
                let request = Request::Texts(TextsRequest::Taken { text: text.id });
                world.step(Event::Asked { link, id, request });
            }
            let at = world.at.plus(Millis::secs(1));
            while world.at < at {
                let event = match world.mode {
                    ClockMode::Real => Event::Tick { at },
                    ClockMode::Manual => command(WorldCommand::TimeTo { at }),
                };
                for effect in world.step(event) {
                    if let Effect::Report {
                        link: to,
                        body:
                            Reported {
                                report: Report::Texts(TextsReport::Received(text)),
                                ..
                            },
                    } = effect
                        && to == link
                    {
                        self.arrived(&text.body);
                    }
                }
                if world.at >= commands::END {
                    // The end of time. What comes later than that never comes.
                    return;
                }
            }
        }
        assert_eq!(self.0, [], "these never arrived");
    }
}

/// Lets `Order` see what each phone sends and gets.
fn follow(orders: &mut BTreeMap<Link, Order>, event: &Event, effects: &[Effect]) {
    match event {
        Event::PhoneCame { link } => _ = orders.insert(*link, Order::new()),
        Event::PhoneLeft { link } => _ = orders.remove(link),
        Event::Asked { link, id, request } => {
            if let Some(order) = orders.get_mut(link) {
                order.asked(*id, request).expect("the numbers grow");
            }
        }
        _ => {}
    }
    for effect in effects {
        let broken = match effect {
            Effect::Answer { link, id, body } => {
                orders.get_mut(link).map(|order| order.answered(*id, body))
            }
            Effect::Report { link, body } => orders.get_mut(link).map(|order| order.reported(body)),
            _ => continue,
        };
        let broken = broken.expect("only phones that are connected are told something");
        assert_eq!(broken, Ok(()), "{event:?} led to {effects:?}");
    }
    for order in orders.values() {
        assert_eq!(order.settled(), Ok(()), "{event:?}");
    }
}

/// Whatever state the calls are in, a phone that connects now can end them all.
fn end_all(mut world: World, mut orders: BTreeMap<Link, Order>, mut id: u64) {
    let link = PHONES + 1;
    let mut step = |event: Event| {
        let effects = world.step(event.clone());
        follow(&mut orders, &event, &effects);
        effects
    };
    step(Event::Command {
        link: 9,
        id: 0,
        command: WorldCommand::NoFaults,
    });
    step(Event::PhoneCame { link });
    id += 1;
    let state = step(Event::Asked {
        link,
        id,
        request: Request::state_of(Device::Calls),
    });
    let [
        Effect::Answer {
            body:
                Answered {
                    result: Ok(Answer::Calls(all)),
                    ..
                },
            ..
        },
    ] = state.as_slice()
    else {
        panic!("a new phone finds the calls: {state:?}");
    };
    for call in &all.calls {
        id += 1;
        let request = Request::Calls(device_api::CallsRequest::HangUp { call: call.id });
        step(Event::Asked { link, id, request });
    }
    assert!(world.calls.all().is_empty(), "{:?}", world.calls);
}

fn choose_event(bytes: &mut Bytes<'_>, id: u64, now: Millis) -> Event {
    let link = Link::from(bytes.below(2)) + 1;
    match bytes.below(16) {
        0 => Event::PhoneCame { link },
        1 if bytes.below(4) == 0 => Event::PhoneLeft { link },
        2 => Event::Tick {
            at: if bytes.yes() {
                now.plus(Millis::choose(bytes))
            } else {
                Millis::choose(bytes)
            },
        },
        3 if bytes.below(8) == 0 => Event::ControlLeft { link },
        1..=9 => Event::Asked {
            link,
            id,
            request: Request::choose(bytes),
        },
        _ => Event::Command {
            link,
            id,
            command: choose_command(bytes, id, now),
        },
    }
}

fn choose_who(bytes: &mut Bytes<'_>) -> Who {
    match bytes.below(8) {
        0 => Who::Hidden,
        1 => Who::Number(PhoneNumber::choose(bytes)),
        2 => Who::Name(String::from("nobody")),
        _ => Who::Name(
            bytes
                .pick(&people::PEOPLE)
                .map_or("", |person| person.name)
                .into(),
        ),
    }
}

/// A random command. Also for fuzzing other cores against the world. `id` makes the texts different from each other.
pub fn choose_command(bytes: &mut Bytes<'_>, id: u64, now: Millis) -> WorldCommand {
    match bytes.below(20) {
        0..=3 => WorldCommand::CallFrom {
            who: choose_who(bytes),
        },
        4 => WorldCommand::TextFrom {
            who: choose_who(bytes),
            body: match bytes.below(8) {
                0 => alloc::format!("{id} {}", IncomingText::choose(bytes).body),
                1 => String::new(),
                _ => alloc::format!("{id}"),
            },
        },
        5..=7 => WorldCommand::OtherSide {
            who: bytes.yes().then(|| choose_who(bytes)),
            does: match bytes.below(3) {
                0 => OtherSide::Answers,
                1 => OtherSide::HangsUp,
                _ => OtherSide::LosesLine,
            },
        },
        8 => WorldCommand::Battery {
            level: Percent::choose(bytes),
        },
        9 => WorldCommand::Charging { on: bytes.yes() },
        10 => WorldCommand::Network(Coverage::None),
        11 => WorldCommand::Network(if bytes.yes() {
            Coverage::Slow
        } else {
            Coverage::Good
        }),
        12 => WorldCommand::Network(Coverage::Exactly(Network::choose(bytes))),
        13 => WorldCommand::TimeBy {
            by: Millis(u64::from(bytes.byte()) * 250),
        },
        14 => WorldCommand::TimeSkip {
            by: Millis(u64::from(bytes.byte()) * 250),
        },
        15 if bytes.below(4) == 0 => WorldCommand::TimeTo {
            at: Millis::choose(bytes),
        },
        15 => WorldCommand::TimeTo {
            at: now.plus(Millis::secs(60)),
        },
        16 => WorldCommand::SetClock(match bytes.below(3) {
            0 => SetClock::Exactly(WallTime::choose(bytes)),
            1 => SetClock::Local(WallTime::choose(bytes).local()),
            _ => SetClock::TimeOfDay {
                hour: bytes.below(26),
                minute: bytes.below(62),
            },
        }),
        17 => WorldCommand::Device {
            device: Device::choose(bytes),
            here: bytes.below(3) > 0,
        },
        18 => WorldCommand::Fault(Fault {
            on: match bytes.pick(&RequestKind::ALL) {
                Some(kind) if bytes.yes() => FaultOn::Request(*kind),
                _ => FaultOn::Device(Device::choose(bytes)),
            },
            kind: match bytes.below(3) {
                0 => FaultKind::Fails,
                1 => FaultKind::Ignored,
                _ => FaultKind::AnswerLost,
            },
            times: bytes.yes().then(|| u32::from(bytes.below(4))),
        }),
        _ => match bytes.below(3) {
            0 => WorldCommand::NoFaults,
            1 => WorldCommand::Situation,
            _ => WorldCommand::Watch,
        },
    }
}
