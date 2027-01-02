//! Texts and contacts.
use super::{calls::unread_words, short};
use crate::{Action, can, names};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::Sender;
use phone_api::{Ask, Contact, Snapshot, Thread};
use ui::{Element, Size, Tone, button, button_with, column, heading, list, row, text};

pub fn view(shown: &Snapshot) -> Element<Action> {
    let mut parts = Vec::from([heading("Texts")]);
    if shown.threads.is_empty() {
        parts.push(text("No texts yet").color(Tone::Muted));
    }
    let names = names::unique(shown.threads.iter().map(names::of_thread));
    for (entry, name) in shown.threads.iter().zip(names) {
        parts.push(thread(entry, name).key(format!("texts {:?}", entry.with)));
    }
    parts.push(heading("Contacts"));
    if shown.contacts.is_empty() {
        parts.push(text("No contacts").color(Tone::Muted));
    }
    let contacts = shown.contacts.iter();
    let names = contacts.map(|contact| names::of(Some(&contact.name), Some(&contact.number)));
    for (entry, name) in shown.contacts.iter().zip(names::unique(names)) {
        parts.push(contact(shown, entry, name).key(format!("contact {}", entry.number)));
    }
    column(Vec::from([
        list(parts).gap(8),
        button("Dialer", Action::Dialer),
    ]))
}

fn thread(thread: &Thread, name: String) -> Element<Action> {
    let mut parts = Vec::from([text(name.clone()).weight(600).shorten(1)]);
    if let Some(last) = thread.messages.last() {
        parts.push(text(last.body.clone()).color(Tone::Muted).shorten(1));
    }
    if thread.unread > 0 {
        parts.push(text(unread_words(thread.unread)).weight(600));
    }
    let open = Action::Texts(thread.with.clone());
    button_with(format!("Texts with {name}"), column(parts), open)
        .fill(Tone::Surface)
        .border(1, Tone::Line)
}

fn contact(shown: &Snapshot, contact: &Contact, name: String) -> Element<Action> {
    let number = contact.number.clone();
    let texts = Action::Texts(Sender::Number(number.clone()));
    let call = Action::Ask(Ask::Dial { number });
    row(Vec::from([
        text(name.clone()).width(Size::Fill(1)).shorten(1),
        short(format!("Text {name}"), "Text", texts),
        short(format!("Call {name}"), "Call", call).enabled(can::dial(shown)),
    ]))
    .gap(8)
}
