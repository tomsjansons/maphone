//! Calls that are going on, and the one that ended.
use super::{short, with_name};
use crate::{Action, can, names, words};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::Tone as Key;
use phone_api::{Ask, EndedCall, ShownCall, ShownState, Snapshot};
use ui::{Element, Size, TextAlign, Tone, button, column, heading, list, row, spacer, text};

const KEYS: [&str; 4] = ["123", "456", "789", "*0#"];

pub fn going_on(shown: &Snapshot, keys: bool) -> Element<Action> {
    let names = names::unique(shown.calls.iter().map(|call| names::of_who(&call.who)));
    let mut parts: Vec<Element<Action>> = Vec::new();
    // In the phone's order, so that a new call comes below, and nothing moves under a finger that is about to tap.
    for (call, name) in shown.calls.iter().zip(&names) {
        parts.push(one(shown, call, name, keys).key(format!("{}", call.id)));
        if keys && can::tone(call) {
            parts.push(tones(call).key("tones"));
        }
    }
    if let Some(ended) = &shown.last_ended {
        let who = names::of_who(&ended.who).name;
        let words = format!("Last call, {who}: {}", words::reason(ended));
        parts.push(text(words).color(Tone::Muted));
    }
    let unread = shown
        .threads
        .iter()
        .fold(0_u32, |sum, thread| sum.saturating_add(thread.unread));
    if unread > 0 {
        parts.push(text(unread_words(unread)).color(Tone::Muted));
    }
    list(parts)
}

pub fn unread_words(unread: u32) -> String {
    format!(
        "{unread} unread {}",
        if unread == 1 { "text" } else { "texts" }
    )
}

/// Who it is, how far it is, and what can be done.
///
/// When a call above ends, this one moves up, and its buttons may come to lie where others just were. So in each state what
/// ends a call is in the left half, and its other buttons are in the right one. Then a tap that comes too late never does the opposite.
fn one(shown: &Snapshot, call: &ShownCall, name: &str, keys: bool) -> Element<Action> {
    let alone = shown.calls.len() == 1;
    let mut parts = Vec::from([heading(name).shorten(2)]);
    // Without a name that can be seen, the number is the heading already.
    if let Some(number) = call.who.number.as_ref().filter(|n| n.as_str() != name) {
        let number = text(String::from(number.as_str())).color(Tone::Muted);
        parts.push(number.shorten(2));
    }
    let mut state = Vec::from([text(words::state(call.state, alone))]);
    if let ShownState::Active { seconds } | ShownState::OnHold { seconds } = call.state {
        state.push(text(words::length(seconds)).weight(600));
    }
    parts.push(row(state).gap(12));

    let id = call.id;
    // Each button says at least what it does, and whose call it is if another call could be meant.
    let act = |word: &str, several: bool, ask: Ask, possible: bool| {
        let label = with_name(word, several.then_some(name));
        let button = short(label, word, Action::Ask(ask));
        button
            .enabled(possible)
            .width(Size::Fill(1))
            .key(format!("{word} {id}"))
    };
    let several = |like: fn(ShownState) -> bool| {
        let calls = shown.calls.iter();
        calls.filter(|call| like(call.state)).count() > 1
    };
    let rings = |state| state == ShownState::RingingHere;
    let hang_up = |word, several| {
        let ask = Ask::HangUp { call: id };
        act(word, several, ask, true).fill(Tone::Danger)
    };
    let end = || hang_up("Hang up", several(|state| state != ShownState::RingingHere));
    let half = || spacer().width(Size::Fill(1));
    let buttons = match call.state {
        ShownState::RingingHere => {
            let (several, can) = (several(rings), can::answer(shown, call));
            let answer = act("Answer", several, Ask::Answer { call: id }, can);
            Vec::from([hang_up("Refuse", several), answer.fill(Tone::Accept)])
        }
        ShownState::Starting | ShownState::RingingThere => Vec::from([end(), half()]),
        ShownState::Active { .. } => {
            let hold = act(
                "Hold",
                false,
                Ask::Hold { call: id },
                can::hold(shown, call),
            );
            Vec::from([end(), hold])
        }
        ShownState::OnHold { .. } => {
            let several = several(|state| matches!(state, ShownState::OnHold { .. }));
            let can = can::resume(shown, call);
            let resume = act("Resume", several, Ask::Resume { call: id }, can);
            Vec::from([end(), resume])
        }
    };
    parts.push(row(buttons).gap(12));
    if can::tone(call) {
        let word = if keys { "Hide keys" } else { "Keys" };
        let keys = button(word, Action::Keys(!keys)).width(Size::Fill(1));
        parts.push(row(Vec::from([half(), keys])).gap(12));
    }
    column(parts)
        .gap(8)
        .padding(12, 16)
        .radius(12)
        .fill(Tone::Surface)
}

fn tones(call: &ShownCall) -> Element<Action> {
    keypad(|key| {
        let tone = Key::new(key)?;
        let call = call.id;
        Some(Action::Ask(Ask::Tone { call, tone }))
    })
}

/// Twelve keys. `press` says what each of them does.
pub fn keypad(press: impl Fn(char) -> Option<Action>) -> Element<Action> {
    let rows = KEYS.iter().map(|keys| {
        let keys = keys.chars().filter_map(|key| {
            let button = button(key, press(key)?).text_size(20);
            Some(button.width(Size::Fill(1)))
        });
        row(keys.collect()).gap(8)
    });
    column(rows.collect()).gap(8)
}

pub fn ended(ended: &EndedCall) -> Element<Action> {
    let name = names::of_who(&ended.who).name;
    let mut words = Vec::from([heading("Call ended"), text(name).shorten(2)]);
    if ended.is_missed() {
        words.push(text("Missed call"));
    }
    words.push(text(words::reason(ended)));
    if let Some(seconds) = ended.seconds {
        words.push(text(words::length(seconds)));
    }
    let words = words.into_iter();
    let words = words.map(|words| words.text_align(TextAlign::Center));
    let close = Ask::DismissEnded { call: ended.id };
    let close = button("Close", Action::Ask(close)).key(format!("close {}", ended.id));
    column(Vec::from([
        spacer(),
        column(words.collect()).gap(8),
        spacer(),
        close,
    ]))
}
