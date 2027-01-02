//! The pages: a snapshot and what the screen remembers, to a tree.
mod calls;
mod dialer;
mod home;
mod texts;

use crate::{Action, Page, TestScreen, words};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use device_api::Device;
use phone_api::{Ask, Snapshot};
use ui::{
    Align, Element, Role, Size, TextAlign, Tone, button, button_with, column, heading, row, spacer,
    text,
};

/// Whether calls take the whole screen now.
pub fn shows_calls(shown: &Snapshot) -> bool {
    !shown.calls.is_empty() || shown.last_ended.is_some()
}

pub fn view(screen: &TestScreen) -> Element<Action> {
    let Some(shown) = &screen.shown else {
        return column(Vec::from([
            spacer(),
            heading("No connection").text_align(TextAlign::Center),
            text("Waiting for the phone service")
                .text_align(TextAlign::Center)
                .color(Tone::Muted),
            spacer(),
        ]))
        .gap(8)
        .padding(16, 16);
    };
    let mut parts = Vec::from([status(shown).key("status")]);
    parts.extend(absent(shown).map(|absent| absent.key("absent")));
    parts.extend(banner(screen, shown).map(|banner| banner.key("banner")));
    let (key, page) = if !shown.calls.is_empty() {
        ("calls", calls::going_on(shown, screen.keys))
    } else if let Some(ended) = &shown.last_ended {
        ("ended", calls::ended(ended))
    } else {
        match &screen.page {
            Page::Home => ("home", home::view(shown)),
            Page::Dialer { number } => ("dialer", dialer::view(shown, number)),
            Page::Texts { with, draft } => ("texts", texts::view(shown, with, draft)),
        }
    };
    parts.push(page.gap(12).height(Size::Fill(1)).key(key));
    column(parts).gap(12).padding(12, 16)
}

/// Clock, network and battery, or in words why not.
fn status(shown: &Snapshot) -> Element<Action> {
    let small = |words: String| text(words).text_size(13);
    let mut parts = Vec::from([
        small(words::clock(shown)),
        spacer(),
        small(words::network(shown)),
        spacer(),
    ]);
    if shown.battery.is_some_and(|battery| battery.charging) {
        parts.push(small("Charging".into()));
    }
    parts.push(small(words::battery(shown)));
    row(parts).gap(6)
}

/// The devices without a place in the line above.
fn absent(shown: &Snapshot) -> Option<Element<Action>> {
    let devices = [Device::Calls, Device::Texts].into_iter();
    let absent = devices.filter_map(|device| words::absent(shown, device));
    let absent: Vec<_> = absent.map(|words| text(words).text_size(13)).collect();
    (!absent.is_empty()).then(|| row(absent).gap(16))
}

/// What went wrong, one at a time.
fn banner(screen: &TestScreen, shown: &Snapshot) -> Option<Element<Action>> {
    let (words, action) = match (&screen.notice, shown.problems.last()) {
        (Some(notice), _) => (notice.clone(), Action::DismissNotice),
        (None, Some(problem)) => {
            let id = problem.id;
            let ask = Ask::DismissProblem { problem: id };
            (words::problem(problem), Action::Ask(ask))
        }
        (None, None) => return None,
    };
    let inside = row(Vec::from([
        text(words).role(Role::Alert).width(Size::Fill(1)),
        // Known by what it dismisses, so a finger that is down doesn't get the next one.
        button("Dismiss", action.clone()).key(format!("{action:?}")),
    ]));
    Some(
        inside
            .gap(8)
            .padding(8, 12)
            .fill(Tone::Surface)
            .border(1, Tone::Line)
            .radius(12),
    )
}

/// A button that says only `word`, but is found by its whole label.
fn short(label: String, word: &str, action: Action) -> Element<Action> {
    if label == word {
        return button(label, action);
    }
    button_with(label, text(word).weight(600), action).align(Align::Center)
}

/// The top of a page one can leave.
fn top(title: Element<Action>) -> Vec<Element<Action>> {
    Vec::from([
        button("Back", Action::Home),
        title.width(Size::Fill(1)).shorten(1),
    ])
}

/// `Hang up`, or `Hang up Mum` if there are several.
fn with_name(word: &str, name: Option<&str>) -> String {
    name.map_or_else(|| word.into(), |name| format!("{word} {name}"))
}
