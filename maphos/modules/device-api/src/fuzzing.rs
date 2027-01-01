//! What must hold for any bytes. Also makes random requests and reports, for the fuzz targets of other crates.
use crate::*;
use alloc::string::String;
use alloc::vec::Vec;
use wire::chance::Bytes;

/// A value made from the bytes of a fuzzer. Values are often small and equal, so that they meet each other.
pub trait Choose: Sized {
    /// Makes one.
    fn choose(bytes: &mut Bytes<'_>) -> Self;
}

impl Choose for CallId {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self(u64::from(bytes.below(8)))
    }
}

impl Choose for TextId {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self(u64::from(bytes.below(8)))
    }
}

impl Choose for Millis {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        match bytes.below(8) {
            0 => Self(bytes.number()),
            1 => Self(u64::MAX),
            _ => Self(u64::from(bytes.byte()) * 500),
        }
    }
}

impl Choose for Percent {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self::new(bytes.below(101)).unwrap_or(Self::ZERO)
    }
}

impl Choose for Tone {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let keys: Vec<Self> = "0123456789*#ABCD".chars().filter_map(Self::new).collect();
        *bytes.pick(&keys).expect("there are keys")
    }
}

impl Choose for PhoneNumber {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        // The people of `world` are among these.
        let number = match bytes.below(10) {
            0 => String::from("112"),
            n => alloc::format!("+9990000000{n}"),
        };
        Self::new(&number).expect("these are numbers")
    }
}

impl Choose for WallTime {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let offset = i16::from(bytes.byte()) * 5 - 640;
        let utc = i64::try_from(bytes.number() >> 16).unwrap_or(0);
        Self::new(utc, offset)
            .unwrap_or_else(|_| Self::new(1_800_000_000_000, offset).expect("in range"))
    }
}

impl Choose for Device {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        *bytes.pick(&Self::ALL).expect("there are devices")
    }
}

impl Choose for Battery {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self {
            level: Percent::choose(bytes),
            charging: bytes.yes(),
        }
    }
}

impl Choose for Network {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let kind = match bytes.below(5) {
            0 => return Self::None,
            1 => NetworkKind::G2,
            2 => NetworkKind::G3,
            3 => NetworkKind::G4,
            _ => NetworkKind::G5,
        };
        Self::On {
            kind,
            strength: Percent::choose(bytes),
        }
    }
}

impl Choose for CallState {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        match bytes.below(8) {
            0 => Self::Starting,
            1 => Self::RingingThere,
            2 => Self::RingingHere,
            3 | 4 => Self::Active {
                since: Millis::choose(bytes),
            },
            5 => Self::OnHold {
                since: Millis::choose(bytes),
            },
            _ => Self::Ended {
                reason: *bytes.pick(&EndReason::ALL).expect("there are reasons"),
            },
        }
    }
}

impl Choose for Call {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self {
            id: CallId::choose(bytes),
            direction: if bytes.yes() {
                Direction::Out
            } else {
                Direction::In
            },
            number: (bytes.below(8) > 0).then(|| PhoneNumber::choose(bytes)),
            state: CallState::choose(bytes),
        }
    }
}

impl Choose for IncomingText {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        Self {
            id: TextId::choose(bytes),
            from: match bytes.below(4) {
                0 => Sender::Name(String::from("Bank")),
                _ => Sender::Number(PhoneNumber::choose(bytes)),
            },
            body: text(bytes),
            sent: WallTime::choose(bytes),
        }
    }
}

fn text(bytes: &mut Bytes<'_>) -> String {
    if bytes.below(20) == 0 {
        return "š".repeat(MAX_TEXT + usize::from(bytes.yes()));
    }
    let length = usize::from(bytes.below(12));
    String::from_utf8_lossy(bytes.take(length)).into_owned()
}

fn few<T: Choose>(bytes: &mut Bytes<'_>) -> Vec<T> {
    (0..bytes.below(4)).map(|_| T::choose(bytes)).collect()
}

impl Choose for Request {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let call = CallId::choose(bytes);
        match bytes.below(16) {
            0..=2 => Self::Calls(CallsRequest::Start {
                number: PhoneNumber::choose(bytes),
            }),
            3 | 4 => Self::Calls(CallsRequest::Answer { call }),
            5 | 6 => Self::Calls(CallsRequest::HangUp { call }),
            7 => Self::Calls(CallsRequest::Hold { call }),
            8 => Self::Calls(CallsRequest::Resume { call }),
            9 => Self::Calls(CallsRequest::Tone {
                call,
                tone: Tone::choose(bytes),
            }),
            10 => Self::Texts(TextsRequest::Send {
                to: PhoneNumber::choose(bytes),
                body: text(bytes),
            }),
            11 => Self::Texts(TextsRequest::Taken {
                text: TextId::choose(bytes),
            }),
            12 | 13 => Self::Time(TimeRequest::WakeAt {
                at: (bytes.below(4) > 0).then(|| Millis::choose(bytes)),
            }),
            _ => Self::state_of(Device::choose(bytes)),
        }
    }
}

impl Choose for Answered {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let at = Millis::choose(bytes);
        let result = match bytes.below(12) {
            0 => Err(Error::Missing),
            1 => Err(Error::Failed),
            2 => Ok(Answer::CallStarted {
                call: CallId::choose(bytes),
            }),
            3 => Ok(Answer::TextSent {
                text: TextId::choose(bytes),
            }),
            4 | 5 => Ok(Answer::Calls(CallsState { calls: few(bytes) })),
            6 => Ok(Answer::Battery(Battery::choose(bytes))),
            7 => Ok(Answer::Network(Network::choose(bytes))),
            8 => Ok(Answer::Time(TimeState {
                clock: WallTime::choose(bytes),
                wake_at: None,
            })),
            9 => {
                let id = TextId::choose(bytes);
                let sent = alloc::vec![SentText {
                    id,
                    state: SentState::Delivered
                }];
                Ok(Answer::Texts(TextsState {
                    started: bytes.number(),
                    waiting: few(bytes),
                    sent,
                }))
            }
            _ => Ok(Answer::Done),
        };
        Self { at, result }
    }
}

impl Choose for Reported {
    fn choose(bytes: &mut Bytes<'_>) -> Self {
        let at = Millis::choose(bytes);
        let report = match bytes.below(16) {
            0 => Report::Here(Device::choose(bytes)),
            1 => Report::Gone(Device::choose(bytes)),
            2 => Report::Texts(TextsReport::Received(IncomingText::choose(bytes))),
            3 => Report::Texts(TextsReport::Delivered {
                text: TextId::choose(bytes),
            }),
            4 => Report::Texts(TextsReport::Failed {
                text: TextId::choose(bytes),
            }),
            5 => Report::Battery(Battery::choose(bytes)),
            6 => Report::Network(Network::choose(bytes)),
            7 => Report::ClockSet(WallTime::choose(bytes)),
            8 => Report::WakeUp,
            _ => Report::Call(Call::choose(bytes)),
        };
        Self { at, report }
    }
}

/// Random messages go through [`Order`]. Whatever it lets pass must keep the promises that the phone relies on.
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let mut order = Order::new();
    let mut now = Millis::default();
    while !bytes.is_empty() {
        let before = order.clone();
        // Mostly in order, as otherwise time alone would stop nearly all of them.
        now = now.plus(Millis(u64::from(bytes.below(4)) * 250));
        let on_time = bytes.below(16) > 0;
        let passed = match bytes.below(4) {
            0 => order.asked(u64::from(bytes.byte()), &Request::choose(&mut bytes)),
            1 => {
                let mut answered = Answered::choose(&mut bytes);
                if on_time {
                    answered.at = now;
                }
                let id = bytes.pick(&before.open_requests()).copied().unwrap_or(0);
                order.answered(id, &answered)
            }
            _ => {
                let mut reported = Reported::choose(&mut bytes);
                if on_time {
                    reported.at = now;
                }
                order.reported(&reported)
            }
        };
        let calls = order.calls();
        if passed.is_err() {
            order = before;
            continue;
        }
        assert!(
            calls.iter().filter(|c| c.state.is_active()).count() <= 1,
            "{calls:?}"
        );
        for call in calls {
            assert!(call.is_possible() && !call.state.is_over(), "{call:?}");
            assert!(call.state.may_end_by(EndReason::HungUpHere), "{call:?}");
            if let Some(old) = before.calls().iter().find(|old| old.id == call.id) {
                assert!(
                    old.state == call.state || old.state.may_become(call.state),
                    "{old:?} {call:?}"
                );
            }
        }
    }
    times(&mut Bytes::new(data));
}

/// Every moment has a date, and the date leads back to it.
fn times(bytes: &mut Bytes<'_>) {
    let time = WallTime::choose(bytes).plus(Millis::choose(bytes));
    let local = time.local();
    assert!(
        local.weekday().is_some_and(|day| (1..=7).contains(&day)),
        "{local:?}"
    );
    let back = WallTime::from_local(local, time.offset_minutes()).expect("it is a date");
    assert_eq!(back.utc_ms(), time.utc_ms() - time.utc_ms() % 1000);
}
