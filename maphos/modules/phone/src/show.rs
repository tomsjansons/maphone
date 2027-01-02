//! What a screen is shown.
use crate::{Effect, Phone};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{PhoneNumber, Sender};
use phone_api::{
    Contact, MAX_CONTACTS, MAX_MESSAGES, MAX_THREADS, Message, Power, Snapshot, Thread, Who,
};

/// Names are cut after so many letters.
const MAX_NAME: usize = 60;
/// How many bytes of a line the texts may take. The rest, at its longest, needs less than 400 kB.
const ROOM: usize = 600_000;

pub(crate) fn short(name: &str) -> String {
    name.chars().take(MAX_NAME).collect()
}

/// The contacts in their order, and the name for each number.
pub(crate) fn contacts(
    mut contacts: Vec<Contact>,
) -> (Vec<Contact>, BTreeMap<PhoneNumber, String>) {
    for contact in &mut contacts {
        contact.name = short(&contact.name);
    }
    contacts.sort_by_cached_key(|contact| contact.name.to_lowercase());
    let names = contacts
        .iter()
        .map(|contact| (contact.number.clone(), contact.name.clone()))
        .collect();
    contacts.truncate(MAX_CONTACTS);
    (contacts, names)
}

pub(crate) fn who(names: &BTreeMap<PhoneNumber, String>, number: Option<PhoneNumber>) -> Who {
    Who {
        name: number
            .as_ref()
            .and_then(|number| names.get(number))
            .cloned(),
        number,
    }
}

/// How long it gets in JSON, at most.
fn room(body: &str) -> usize {
    let each = body.chars().map(|letter| match letter {
        '"' | '\\' => 2,
        letter if letter.is_ascii_control() => 6,
        letter => letter.len_utf8(),
    });
    each.sum()
}

impl Phone {
    /// Shows every screen what is new.
    pub(crate) fn show(&mut self) {
        if self.screens.is_empty() {
            return;
        }
        let now = self.snapshot();
        let changed = self.shown.as_ref() != Some(&now);
        for (screen, told) in &mut self.screens {
            if changed || !*told {
                *told = true;
                self.out.push(Effect::Show {
                    screen: *screen,
                    snapshot: now.clone(),
                });
            }
        }
        self.shown = Some(now);
    }

    /// Everything a screen shows now.
    pub fn snapshot(&self) -> Snapshot {
        let devices = Snapshot {
            battery: self.battery,
            devices: self.line.devices,
            ..Snapshot::starting()
        };
        if !self.on {
            return Snapshot {
                power: Power::Off,
                ..devices
            };
        }
        let clock = self.clock.map(|(clock, set)| {
            let mut local = clock.plus(self.now.since(set)).local();
            local.second = 0;
            local
        });
        Snapshot {
            clock,
            network: self.network,
            calls: self.shown_calls(),
            last_ended: self.calls.last_ended.clone(),
            threads: self.threads(),
            contacts: self.contacts.clone(),
            problems: self.problems.clone(),
            ..devices
        }
    }

    /// The newest text of each thread first, so that none is without one. Then as many others as there is room for, from the
    /// newest.
    fn threads(&self) -> Vec<Thread> {
        let mut threads: Vec<Thread> = Vec::new();
        let mut places: BTreeMap<&Sender, usize> = BTreeMap::new();
        let mut left = ROOM;
        let message = |text: &crate::Text| Message {
            id: text.id,
            body: text.body.clone(),
            time: text.time.map(|time| time.local()),
            state: text.state,
        };
        for text in self.texts.all.values().rev() {
            if let Some(thread) = places.get(&text.with).and_then(|n| threads.get_mut(*n)) {
                thread.unread = thread.unread.saturating_add(u32::from(!text.read));
            } else if threads.len() < MAX_THREADS {
                places.insert(&text.with, threads.len());
                left = left.saturating_sub(room(&text.body));
                let name = match &text.with {
                    Sender::Number(number) => self.names.get(number).cloned(),
                    Sender::Name(_) => None,
                };
                threads.push(Thread {
                    with: text.with.clone(),
                    name,
                    unread: u32::from(!text.read),
                    messages: alloc::vec![message(text)],
                    has_more: false,
                });
            }
        }
        let mut count = threads.len();
        for text in self.texts.all.values().rev() {
            let Some(thread) = places.get(&text.with).and_then(|n| threads.get_mut(*n)) else {
                continue;
            };
            let first = thread.messages.first().map(|message| message.id);
            if thread.has_more || first == Some(text.id) {
                continue;
            }
            let needs = room(&text.body);
            if count < MAX_MESSAGES && needs <= left {
                count += 1;
                left -= needs;
                thread.messages.push(message(text));
            } else {
                thread.has_more = true;
            }
        }
        for thread in &mut threads {
            thread.messages.reverse();
        }
        threads
    }
}
