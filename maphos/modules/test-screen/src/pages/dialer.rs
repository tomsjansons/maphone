//! Typing a number.
use super::{calls::keypad, top};
use crate::{Action, can, number};
use alloc::string::String;
use alloc::vec::Vec;
use device_api::Sender;
use phone_api::{Ask, Snapshot};
use ui::{Element, Size, Tone, button, column, field, heading, list, row};

pub fn view(shown: &Snapshot, typed: &str) -> Element<Action> {
    let number = number(typed);
    let call = number
        .clone()
        .map(|number| Action::Ask(Ask::Dial { number }));
    let call = call.filter(|_| can::dial(shown));
    let texts = number.map(|number| Action::Texts(Sender::Number(number)));
    let wide = |button: Element<Action>| button.width(Size::Fill(1));
    // What can't be done has no action, but a button needs one. It is disabled then.
    let maybe = |word: &str, action: Option<Action>| {
        let possible = action.is_some();
        wide(button(word, action.unwrap_or(Action::Dialer)).enabled(possible))
    };
    let mut field = field("Number", String::from(typed), Action::Number);
    if let Some(call) = call.clone() {
        field = field.submit(call);
    }
    let more = Vec::from([
        wide(button("+", Action::Digit('+')).text_size(20)),
        wide(button("Delete", Action::Delete)),
    ]);
    column(Vec::from([
        row(top(heading("Dialer"))).gap(12),
        field,
        list(Vec::from([
            keypad(|key| Some(Action::Digit(key))),
            row(more).gap(8),
        ]))
        .gap(8),
        row(Vec::from([
            maybe("Text", texts),
            maybe("Call", call).fill(Tone::Accept),
        ]))
        .gap(12),
    ]))
}
