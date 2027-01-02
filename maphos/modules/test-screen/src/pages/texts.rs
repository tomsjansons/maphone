//! The texts with one other side.
use super::{short, top, with_name};
use crate::{Action, can, names, words};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::{PhoneNumber, Sender};
use phone_api::{Ask, Message, MessageId, MessageState, Snapshot};
use ui::{Element, Size, Tone, button, column, field, heading, list, row, spacer, text};

pub fn view(shown: &Snapshot, with: &Sender, draft: &str) -> Element<Action> {
    let thread = shown.threads.iter().find(|thread| thread.with == *with);
    let contact = |number: &PhoneNumber| {
        let mut contacts = shown.contacts.iter();
        contacts.find(|contact| contact.number == *number)
    };
    let name = match (thread, with) {
        (Some(thread), _) => names::of_thread(thread).name,
        (None, Sender::Number(number)) => {
            let name = contact(number).map(|contact| contact.name.as_str());
            names::of_sender(with, name).name
        }
        (None, Sender::Name(_)) => names::of_sender(with, None).name,
    };
    let mut top = top(heading(name));
    let answer = match with {
        Sender::Number(number) => {
            let number = number.clone();
            let call = Action::Ask(Ask::Dial {
                number: number.clone(),
            });
            top.push(button("Call", call).enabled(can::dial(shown)));
            write(shown, number, draft)
        }
        Sender::Name(_) => text("This sender can't be answered").color(Tone::Muted),
    };
    let messages = thread.map_or(&[][..], |thread| &thread.messages);
    let again = names_to_repeat(messages);
    // The newest first, as a list starts at its top.
    let entries = messages.iter().rev();
    let mut entries: Vec<_> = entries.map(|one| message(shown, one, &again)).collect();
    if entries.is_empty() {
        entries.push(text("No texts yet").color(Tone::Muted));
    }
    if thread.is_some_and(|thread| thread.has_more) {
        entries.push(text("Older texts aren't shown").color(Tone::Muted));
    }
    column(Vec::from([
        row(top).gap(12),
        answer,
        list(entries).gap(8).key(format!("{with:?}")),
    ]))
}

fn write(shown: &Snapshot, to: PhoneNumber, draft: &str) -> Element<Action> {
    let body = String::from(draft);
    let send = Action::Ask(Ask::SendText { to, body });
    let possible = !draft.is_empty() && can::send(shown);
    let mut field = field("Message", draft, Action::Draft).width(Size::Fill(1));
    if possible {
        field = field.submit(send.clone());
    }
    row(Vec::from([field, button("Send", send).enabled(possible)])).gap(8)
}

fn can_repeat(message: &Message) -> bool {
    matches!(message.state, MessageState::Failed | MessageState::Unknown)
}

/// What tells the buttons `Send again` apart, if there are several: the start of the text.
fn names_to_repeat(messages: &[Message]) -> Vec<(MessageId, String)> {
    let failed = || messages.iter().filter(|message| can_repeat(message));
    if failed().count() < 2 {
        return Vec::new();
    }
    let start = failed().map(|message| names::Name {
        name: message.body.chars().take(20).collect(),
        more: None,
    });
    let ids = failed().map(|message| message.id);
    ids.zip(names::unique(start)).collect()
}

fn message(shown: &Snapshot, message: &Message, again: &[(MessageId, String)]) -> Element<Action> {
    let mut state = Vec::from([text(words::message(message.state))]);
    if let Some(time) = &message.time {
        state.push(text(words::moment(time)));
    }
    let state = state.into_iter().map(|part| part.text_size(13));
    let mut parts = Vec::from([text(message.body.clone()), row(state.collect()).gap(12)]);
    if can_repeat(message) {
        let name = again.iter().find(|(id, _)| *id == message.id);
        let label = with_name("Send again", name.map(|(_, name)| name.as_str()));
        let ask = Ask::SendAgain {
            message: message.id,
        };
        let button = short(label, "Send again", Action::Ask(ask));
        parts.push(button.enabled(can::send(shown)));
    }
    let came = message.state == MessageState::Received;
    let tone = if came { Tone::Surface } else { Tone::Field };
    let bubble = column(parts)
        .gap(4)
        .padding(8, 12)
        .radius(12)
        .fill(tone)
        .border(1, Tone::Line)
        .width(Size::Fill(1));
    // Theirs on the left, ours on the right.
    let space = spacer().width(Size::Fixed(40));
    let both = if came {
        Vec::from([bubble, space])
    } else {
        Vec::from([space, bubble])
    };
    row(both).key(format!("{}", message.id.0))
}
