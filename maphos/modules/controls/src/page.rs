//! What the world has told, and the buttons to change it.
use crate::{Action, Controls};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::{CallState, Device, Millis, Percent, RequestKind};
use scenario::request_word;
use sim_api::{
    ClockMode, Coverage, FaultKind, FaultOn, Live, OtherSide, Situation, Who, WorldCommand,
    WorldDone,
};
use ui::{
    Align, Element, Role, Size, TextAlign, Tone, button, button_with, column, field, heading, list,
    row, spacer, text,
};

pub fn view(controls: &Controls) -> Element<Action> {
    let Some(now) = &controls.shown else {
        return column(Vec::from([
            spacer(),
            heading("No connection").text_align(TextAlign::Center),
            text("Waiting for the world")
                .text_align(TextAlign::Center)
                .color(Tone::Muted),
            spacer(),
        ]))
        .gap(8)
        .padding(16, 16);
    };
    let mut parts = Vec::new();
    // Above the list, or nobody would see it.
    parts.extend(controls.notice.as_ref().map(|notice| {
        text(notice.clone())
            .role(Role::Alert)
            .fill(Tone::Surface)
            .border(1, Tone::Danger)
            .radius(8)
            .padding(8, 12)
            .key("notice")
    }));
    let sections = [
        ("calls", calls(now)),
        ("people", people(controls, now)),
        ("time", time(now)),
        ("battery", battery(now)),
        ("network", network(now)),
        ("devices", devices(now)),
        ("faults", faults(controls, now)),
    ];
    let sections = sections.into_iter().filter(|(_, parts)| !parts.is_empty());
    let sections = sections.map(|(key, parts)| column(parts).gap(8).key(key));
    parts.push(list(sections.collect()).gap(20).key("sections"));
    column(parts).gap(12).padding(12, 16)
}

/// As wide as the one next to it.
fn half(label: impl Into<String>, action: Action) -> Element<Action> {
    button(label, action).width(Size::Fill(1))
}

fn tell(label: impl Into<String>, command: WorldCommand) -> Element<Action> {
    half(label, Action::Tell(command))
}

/// A button that says only `word`, but is found by its whole label.
fn short(label: String, word: &str, command: WorldCommand) -> Element<Action> {
    button_with(label, text(word).weight(600), Action::Tell(command))
        .align(Align::Center)
        .width(Size::Fill(1))
}

/// Something that is on or off.
fn switch(label: String, word: &str, on: bool, action: Action) -> Element<Action> {
    let inside = row(Vec::from([
        text(word).weight(600).width(Size::Fill(1)),
        text(if on { "on" } else { "off" }),
    ]));
    button_with(label, inside.gap(8), action)
        .role(Role::Switch)
        .value(on.to_string())
        .width(Size::Fill(1))
}

/// Two in each row.
fn pairs(buttons: impl IntoIterator<Item = Element<Action>>) -> Vec<Element<Action>> {
    let mut rows = Vec::new();
    let mut buttons = buttons.into_iter();
    while let Some(first) = buttons.next() {
        let second = buttons.next();
        // So that the last one isn't twice as wide.
        let second = second.unwrap_or_else(|| text("").width(Size::Fill(1)));
        rows.push(row(Vec::from([first, second])).gap(8).align(Align::Stretch));
    }
    rows
}

fn calls(now: &Situation) -> Vec<Element<Action>> {
    let mut parts = Vec::new();
    let mut seen = BTreeSet::new();
    for Live { with, call } in &now.calls {
        let state = WorldDone::Call {
            call: call.id,
            with: with.clone(),
            state: call.state,
        };
        parts.push(text(state.to_string()).key(format!("call {}", call.id.0)));
        // The world can't tell two calls with the same person apart, so neither can a button.
        if !seen.insert(with) {
            continue;
        }
        let named = now.people.iter();
        let mut named = named.filter(|person| Some(&person.number) == call.number.as_ref());
        let who = match (named.next(), &call.number) {
            (Some(person), _) => Who::Name(person.name.clone()),
            (None, Some(number)) => Who::Number(number.clone()),
            (None, None) => Who::Hidden,
        };
        let side = |label: String, does| {
            let who = Some(who.clone());
            tell(label, WorldCommand::OtherSide { who, does })
        };
        let going_out = call.state.is_going_out();
        if going_out {
            parts.push(side(format!("{with} answers"), OtherSide::Answers));
        }
        parts.push(side(format!("{with} hangs up"), OtherSide::HangsUp));
        if !going_out && !matches!(call.state, CallState::Ended { .. }) {
            parts.push(side(format!("Line to {with} lost"), OtherSide::LosesLine));
        }
    }
    if !parts.is_empty() {
        parts.insert(0, heading("Calls"));
    }
    parts
}

fn people(controls: &Controls, now: &Situation) -> Vec<Element<Action>> {
    let mut parts = Vec::from([
        heading("People"),
        field("Text", controls.text.clone(), Action::Text),
    ]);
    let buttons = now.people.iter().flat_map(|person| {
        let name = &person.name;
        let who = Who::Name(name.clone());
        let body = controls.text.clone();
        let calls = WorldCommand::CallFrom { who: who.clone() };
        let texts = WorldCommand::TextFrom { who, body };
        [
            tell(format!("{name} calls"), calls),
            tell(format!("{name} texts"), texts).enabled(!controls.text.is_empty()),
        ]
    });
    let hidden = WorldCommand::CallFrom { who: Who::Hidden };
    let hidden = tell("A hidden number calls", hidden);
    parts.extend(pairs(buttons.chain([hidden])));
    if now.texts_waiting > 0 {
        parts.push(text(format!("Texts on their way: {}", now.texts_waiting)));
    }
    if now.phones != 1 {
        parts.push(text(format!("Phones connected: {}", now.phones)));
    }
    parts
}

fn time(now: &Situation) -> Vec<Element<Action>> {
    let clock = now.clock.local();
    let mut words = format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        clock.year, clock.month, clock.day, clock.hour, clock.minute
    );
    // With the laptop's clock the seconds would be old at once.
    if now.mode == ClockMode::Manual {
        words.push_str(&format!(":{:02}", clock.second));
    }
    let skips = [
        ("+1 s", 1),
        ("+10 s", 10),
        ("+1 min", 60),
        ("+10 min", 600),
        ("+1 hour", 3600),
        ("+1 day", 86_400),
    ];
    let skips = skips.map(|(label, secs)| {
        let by = Millis::secs(secs);
        tell(label, WorldCommand::TimeSkip { by })
    });
    let mut parts = Vec::from([heading("Time"), text(words)]);
    parts.extend(pairs(skips));
    parts.push(text("Only the clock, without time passing:").color(Tone::Muted));
    parts.extend(pairs([
        half("Clock -1 hour", Action::SetBy(-1)),
        half("Clock +1 hour", Action::SetBy(1)),
    ]));
    parts
}

fn battery(now: &Situation) -> Vec<Element<Action>> {
    let level = now.battery.level.get();
    let steps = [("-10", -10), ("-1", -1), ("+1", 1), ("+10", 10)];
    let steps = steps.map(|(word, by)| {
        let to = level.saturating_add_signed(by).min(100);
        let level = Percent::new(to).unwrap_or(Percent::FULL);
        let command = WorldCommand::Battery { level };
        short(format!("Battery {word}"), word, command).enabled(level != now.battery.level)
    });
    let on = now.battery.charging;
    let charging = Action::Tell(WorldCommand::Charging { on: !on });
    Vec::from([
        heading("Battery"),
        text(format!("{level} %")),
        row(steps.into()).gap(8),
        switch("Charging".into(), "Charging", on, charging),
    ])
}

fn network(now: &Situation) -> Vec<Element<Action>> {
    let all = [
        ("None", Coverage::None),
        ("Slow", Coverage::Slow),
        ("Good", Coverage::Good),
    ];
    let all = all.map(|(word, to)| {
        let command = WorldCommand::Network(to);
        short(format!("Network {}", word.to_lowercase()), word, command)
    });
    Vec::from([
        heading("Network"),
        text(WorldDone::Network(now.network).to_string()),
        row(all.into()).gap(8),
    ])
}

fn devices(now: &Situation) -> Vec<Element<Action>> {
    let all = Device::ALL.into_iter().map(|device| {
        let here = !now.missing.contains(&device);
        let action = Action::Tell(WorldCommand::Device {
            device,
            here: !here,
        });
        switch(format!("Device {device}"), device.name(), here, action)
    });
    let mut parts = Vec::from([heading("Devices")]);
    parts.extend(pairs(all));
    parts
}

fn faults(controls: &Controls, now: &Situation) -> Vec<Element<Action>> {
    let mut parts = Vec::from([heading("Faults")]);
    let faults = now.faults.iter().map(|fault| text(fault.to_string()));
    parts.extend(faults);
    parts.push(tell("No faults", WorldCommand::NoFaults).enabled(!now.faults.is_empty()));
    parts.push(text("What goes wrong from now on:").color(Tone::Muted));
    let kinds = [
        ("Requests fail", FaultKind::Fails),
        ("Requests are ignored", FaultKind::Ignored),
        ("Answers are lost", FaultKind::AnswerLost),
    ];
    let kinds = kinds.map(|(label, kind)| {
        let chosen = controls.kind == kind;
        switch(label.into(), label, chosen, Action::Kind(kind))
    });
    parts.extend(kinds);
    let once = Action::Once(!controls.once);
    parts.push(switch("Only once".into(), "Only once", controls.once, once));
    parts.push(text("For all requests to a device:").color(Tone::Muted));
    let fault = |word: &str, on| half(format!("Fault {word}"), Action::Fault(on));
    let devices = Device::ALL.into_iter();
    parts.extend(pairs(
        devices.map(|device| fault(device.name(), FaultOn::Device(device))),
    ));
    parts.push(text("For one kind of request:").color(Tone::Muted));
    let kinds = RequestKind::ALL.into_iter();
    parts.extend(pairs(
        kinds.map(|kind| fault(request_word(kind), FaultOn::Request(kind))),
    ));
    parts
}
