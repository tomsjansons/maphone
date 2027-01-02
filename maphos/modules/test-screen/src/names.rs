//! What people and things are called, each differently, as a tap by label needs one that is unique.
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::{PhoneNumber, Sender};
use phone_api::{Thread, Who};

/// A name, and what is added to it if somebody else has the same.
pub struct Name {
    pub name: String,
    pub more: Option<String>,
}

/// The name if there is one that can be seen, or else the number.
pub fn of(name: Option<&str>, number: Option<&PhoneNumber>) -> Name {
    match (name.filter(|name| !name.trim().is_empty()), number) {
        (Some(name), number) => Name {
            name: name.into(),
            more: number.map(ToString::to_string),
        },
        (None, Some(number)) => Name {
            name: number.to_string(),
            more: None,
        },
        (None, None) => Name {
            name: "Hidden number".into(),
            more: None,
        },
    }
}

pub fn of_who(who: &Who) -> Name {
    of(who.name.as_deref(), who.number.as_ref())
}

pub fn of_sender(with: &Sender, name: Option<&str>) -> Name {
    match with {
        Sender::Number(number) => of(name, Some(number)),
        Sender::Name(name) if name.trim().is_empty() => Name {
            name: "Unknown sender".into(),
            more: None,
        },
        Sender::Name(name) => Name {
            name: name.clone(),
            more: None,
        },
    }
}

pub fn of_thread(thread: &Thread) -> Name {
    of_sender(&thread.with, thread.name.as_deref())
}

/// The names in the same order. Of those that are the same, all but the first get the number too, and if that isn't
/// enough, a count.
pub fn unique(names: impl Iterator<Item = Name>) -> Vec<String> {
    let mut used = BTreeSet::new();
    let mut all = Vec::new();
    for Name { name, more } in names {
        let longer = more.map_or_else(|| name.clone(), |more| format!("{name} {more}"));
        let counted = (2..).map(|n: u32| format!("{longer} ({n})"));
        let mut choices = [name, longer.clone()].into_iter().chain(counted);
        if let Some(name) = choices.find(|name| !used.contains(name)) {
            used.insert(name.clone());
            all.push(name);
        }
    }
    all
}
