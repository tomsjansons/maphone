//! What must hold whatever the device layer says, even if it keeps to no rule. A device layer that does is in `phone-world`.
use crate::*;
use alloc::collections::BTreeSet;
use device_api::{CallId, Choose, IncomingText, Sender, Tone};
use phone_api::{MessageId, MessageState, Power, ShownState};
use wire::chance::Bytes;

/// Random events, as if the device layer, the disk and the screens were mad. Asserted after every step:
/// - the same events again give the same effects
/// - never two active calls on the screen, and nothing but black when the phone is off
/// - a snapshot fits into a line
/// - each request of a screen gets one answer at most, and all of them when everything is stored
/// - a text is sent only when it was stored just now as one to send, and never while the phone is off
/// - a number always means the same text, whatever was in the data folder
/// - what the phone can't have written is never shown
/// - the phone never asks to be woken at a moment that has passed
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let kept = Kept {
        contacts: (0..bytes.below(4))
            .map(|n| Contact {
                name: alloc::format!("{n}"),
                number: PhoneNumber::choose(&mut bytes),
            })
            .collect(),
        texts: (0..bytes.below(4))
            .map(|n| choose_text(&mut bytes, n))
            .collect(),
        last_text: u64::from(bytes.byte()),
    };
    // Also those that can't be read: their files stay.
    let mut numbers: BTreeMap<MessageId, (Sender, String)> = BTreeMap::new();
    for text in &kept.texts {
        numbers.insert(text.id, (text.with.clone(), text.body.clone()));
    }
    let (mut phone, mut again) = (Phone::new(kept.clone()), Phone::new(kept));
    // What the phone waits for.
    let (mut asked, mut storing) = (Vec::new(), Vec::new());
    let mut waiting = BTreeSet::new();
    let mut id = 0;
    while !bytes.is_empty() {
        id += 1;
        let event = match bytes.below(16) {
            0 => Event::DevicesCame,
            1 if bytes.below(4) == 0 => Event::DevicesLeft,
            2 => Event::ScreenCame {
                screen: u64::from(bytes.below(2)),
            },
            3 if bytes.below(4) == 0 => Event::ScreenLeft {
                screen: u64::from(bytes.below(2)),
            },
            1..=3 => Event::Nudge,
            4..=7 => {
                let screen = u64::from(bytes.below(2));
                waiting.insert((screen, id));
                let ask = choose_ask(&mut bytes, &phone);
                Event::Asked { screen, id, ask }
            }
            8 | 9 => Event::Stored {
                id: bytes
                    .pick(&storing)
                    .map_or(u64::from(bytes.byte()), |(id, _): &(u64, Text)| *id),
                ok: bytes.below(4) > 0,
            },
            10..=12 => Event::Answered {
                id: bytes
                    .pick(&asked)
                    .copied()
                    .unwrap_or(u64::from(bytes.byte())),
                body: Answered::choose(&mut bytes),
            },
            _ => Event::Reported {
                body: Reported::choose(&mut bytes),
            },
        };
        let mut stored = None;
        if let Event::Stored { id, ok } = event
            && let Some(place) = storing.iter().position(|(storing, _)| *storing == id)
        {
            let (_, text) = storing.remove(place);
            stored = Some(text).filter(|text| ok && text.state == MessageState::Sending);
        }
        let effects = phone.step(event.clone());
        assert_eq!(
            effects,
            again.step(event),
            "the same input gives the same output"
        );
        for effect in effects {
            match effect {
                Effect::Ask { id, request } => {
                    if let Request::WakeAt { at: Some(at) } = request {
                        assert!(at > phone.now, "{at:?} {:?}", phone.now);
                    }
                    if let Request::Texts(device_api::TextsRequest::Send { to, body }) = request {
                        let text = stored.take().map(|text| (text.with, text.body));
                        assert_eq!(text, Some((Sender::Number(to), body)), "not stored");
                        assert!(phone.on, "sent while the phone is off");
                    }
                    asked.push(id);
                }
                Effect::Store { id, text } => {
                    assert_eq!(text.check(), Ok(()));
                    let same = (text.with.clone(), text.body.clone());
                    let known = numbers.entry(text.id).or_insert_with(|| same.clone());
                    assert_eq!(*known, same, "two texts are {:?}", text.id);
                    storing.push((id, text));
                }
                Effect::Reply { screen, id, .. } => {
                    assert!(waiting.remove(&(screen, id)), "a second answer");
                }
                Effect::Show { snapshot, .. } => check(&snapshot),
                Effect::Ignored { .. } => {}
            }
        }
    }
    for (id, _) in storing {
        for effect in phone.step(Event::Stored { id, ok: true }) {
            if let Effect::Reply { screen, id, .. } = effect {
                waiting.remove(&(screen, id));
            }
        }
    }
    assert!(waiting.is_empty(), "these got no answer: {waiting:?}");
}

fn check(snapshot: &Snapshot) {
    let active = |call: &&phone_api::ShownCall| matches!(call.state, ShownState::Active { .. });
    assert!(
        snapshot.calls.iter().filter(active).count() <= 1,
        "{:?}",
        snapshot.calls
    );
    if snapshot.power == Power::Off {
        assert!(snapshot.calls.is_empty() && snapshot.threads.is_empty());
    }
    for thread in &snapshot.threads {
        for message in &thread.messages {
            let long = message.body.chars().nth(device_api::MAX_TEXT).is_some();
            let to_a_name =
                matches!(thread.with, Sender::Name(_)) && message.state != MessageState::Received;
            assert!(!long && !to_a_name, "{message:?}");
        }
    }
    assert!(wire::encode(snapshot).is_ok(), "a snapshot is too long");
}

/// One from the data folder, perhaps one that no phone wrote. `n` makes them different from each other.
fn choose_text(bytes: &mut Bytes<'_>, n: u8) -> Text {
    let text = IncomingText::choose(bytes);
    let states = [
        MessageState::Received,
        MessageState::Sending,
        MessageState::Sent,
        MessageState::Failed,
    ];
    Text {
        id: MessageId(match bytes.below(8) {
            0 => u64::MAX - u64::from(n),
            1 => texts::HIGHEST - u64::from(n),
            few => u64::from(few) * 4 + u64::from(n),
        }),
        with: text.from,
        body: match bytes.below(32) {
            0 => "\u{1}".repeat(200_000),
            _ => alloc::format!("{n} {}", text.body),
        },
        time: bytes.yes().then_some(text.sent),
        state: *bytes.pick(&states).unwrap_or(&MessageState::Unknown),
        read: bytes.yes(),
        device: bytes.yes().then_some(DeviceText {
            started: u64::from(bytes.below(2)),
            id: text.id,
        }),
    }
}

/// Something that a user does, mostly with what the phone shows now. Each new text is another one.
pub fn choose_ask(bytes: &mut Bytes<'_>, phone: &Phone) -> Ask {
    let shown = phone.snapshot();
    let new = phone.texts.next_number();
    let calls: Vec<CallId> = shown.calls.iter().map(|call| call.id).collect();
    let call = match bytes.pick(&calls) {
        Some(call) if bytes.below(8) > 0 => *call,
        _ => CallId::choose(bytes),
    };
    match bytes.below(24) {
        0..=4 => Ask::Dial {
            number: PhoneNumber::choose(bytes),
        },
        5..=7 => Ask::Answer { call },
        8 | 9 => Ask::HangUp { call },
        10 => Ask::Hold { call },
        11 | 12 => Ask::Resume { call },
        13 => Ask::Tone {
            call,
            tone: Tone::choose(bytes),
        },
        14 | 15 => Ask::SendText {
            to: PhoneNumber::choose(bytes),
            body: match bytes.below(8) {
                0 => String::new(),
                1 => {
                    let length = device_api::MAX_TEXT + usize::from(bytes.yes());
                    alloc::format!("{new:a>length$}")
                }
                _ => alloc::format!("no {new}"),
            },
        },
        16 | 17 => {
            let texts = phone.texts.all.keys().copied().collect::<Vec<_>>();
            Ask::SendAgain {
                message: bytes.pick(&texts).copied().unwrap_or(MessageId(1)),
            }
        }
        18 | 19 => {
            let threads = shown.threads.iter().map(|thread| thread.with.clone());
            let threads = threads.collect::<Vec<_>>();
            Ask::MarkRead {
                with: bytes
                    .pick(&threads)
                    .cloned()
                    .unwrap_or(Sender::Name("?".into())),
            }
        }
        20 => Ask::DismissEnded { call },
        21 => Ask::DismissProblem {
            problem: shown.problems.first().map_or(ProblemId(1), |p| p.id),
        },
        22 if bytes.below(4) == 0 => Ask::TurnOff,
        _ => Ask::TurnOn,
    }
}
