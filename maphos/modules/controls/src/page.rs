//! What the world has told, and the buttons to change it.
use crate::{Action, Controls};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use device_api::{CallId, CallState, Device, Millis, Percent, RequestKind};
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
    let sections = [
        ("texts", texts(now)),
        ("people", people(controls, now)),
        ("time", time(now)),
        ("battery", battery(now)),
        ("network", network(now)),
        ("devices", devices(now)),
        ("faults", faults(controls, now)),
    ];
    let sections = sections.map(|(key, parts)| column(parts).gap(8).key(key));
    // Nothing that can be clicked may move because of a call or a notice, or a second click would hit something else. So both have a
    // place that is always there and always as large, and so has everything in the sections that comes and goes.
    column(Vec::from([
        calls(controls, now).height(Size::Fill(2)).key("calls"),
        list(sections.into())
            .gap(20)
            .height(Size::Fill(5))
            .key("sections"),
        notice(controls),
    ]))
    .gap(12)
    .padding(12, 16)
}

fn notice(controls: &Controls) -> Element<Action> {
    let (said, tone) = match &controls.notice {
        Some(why) => (text(why.clone()).role(Role::Alert), Tone::Danger),
        None => (text("Nothing went wrong").color(Tone::Muted), Tone::Line),
    };
    // Two lines. What is longer can be scrolled.
    place(Vec::from([said]), 64).border(1, tone).key("notice")
}

/// Always this high, whatever is in it.
fn place(parts: Vec<Element<Action>>, height: u16) -> Element<Action> {
    list(parts)
        .height(Size::Fixed(height))
        .fill(Tone::Surface)
        .border(1, Tone::Line)
        .radius(8)
        .padding(8, 12)
}

/// As wide as the one next to it.
fn half(label: impl Into<String>, action: Action) -> Element<Action> {
    button(label, action).width(Size::Fill(1))
}

fn tell(label: impl Into<String>, command: WorldCommand) -> Element<Action> {
    half(label, Action::Tell(command))
}

/// Words inside a button that is found by its whole label. So they have that too, and nobody finds the button by less.
fn inside(label: &str, word: &str) -> Element<Action> {
    text(word).label(label)
}

/// A button that says only `word`.
fn short(label: String, word: &str, command: WorldCommand) -> Element<Action> {
    let word = inside(&label, word).weight(600);
    button_with(label, word, Action::Tell(command))
        .align(Align::Center)
        .width(Size::Fill(1))
}

/// Something that is on or off.
fn switch(label: String, word: &str, on: bool, action: Action) -> Element<Action> {
    let words = row(Vec::from([
        inside(&label, word).weight(600).width(Size::Fill(1)),
        inside(&label, if on { "on" } else { "off" }),
    ]));
    button_with(label, words.gap(8), action)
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

/// Each call in its place, and in each place the same buttons whatever its state. What isn't possible now can't be tapped.
fn calls(controls: &Controls, now: &Situation) -> Element<Action> {
    // The world can't tell two calls with the same person apart, so only the first has buttons.
    let mut seen = BTreeSet::new();
    let mut shown: BTreeMap<CallId, Element<Action>> = BTreeMap::new();
    for live in &now.calls {
        let buttons = seen.insert(&live.with);
        shown.insert(live.call.id, call(now, live, buttons));
    }
    let mut parts = Vec::new();
    for (n, id) in controls.places.iter().enumerate() {
        let call = id.and_then(|id| shown.remove(&id));
        let call = call.unwrap_or_else(|| column(Vec::new()));
        parts.push(call.height(Size::Fixed(CALL)).key(format!("place {n}")));
    }
    let tone = if parts.is_empty() {
        parts.push(text("No calls").color(Tone::Muted));
        Tone::Line
    } else {
        Tone::Accept
    };
    place(parts, 0).gap(8).border(1, tone)
}

/// How high a call is: a line, and buttons below.
const CALL: u16 = 76;

fn call(now: &Situation, Live { with, call }: &Live, buttons: bool) -> Element<Action> {
    let state = WorldDone::Call {
        call: call.id,
        with: with.clone(),
        state: call.state,
    };
    let state = text(state.to_string()).shorten(1);
    if !buttons {
        return column(Vec::from([state]));
    }
    let mut people = now.people.iter();
    let named = people.find(|person| Some(&person.number) == call.number.as_ref());
    let who = match (named, &call.number) {
        (Some(person), _) => Who::Name(person.name.clone()),
        (None, Some(number)) => Who::Number(number.clone()),
        (None, None) => Who::Hidden,
    };
    let side = |label: String, word, does, can| {
        let who = Some(who.clone());
        short(label, word, WorldCommand::OtherSide { who, does })
            .padding(12, 4)
            .enabled(can)
    };
    let going_out = call.state.is_going_out();
    let over = matches!(call.state, CallState::Ended { .. });
    let all = [
        side(
            format!("{with} answers"),
            "Answers",
            OtherSide::Answers,
            going_out,
        ),
        side(
            format!("{with} hangs up"),
            "Hangs up",
            OtherSide::HangsUp,
            !over,
        ),
        side(
            format!("Line to {with} lost"),
            "Line lost",
            OtherSide::LosesLine,
            !going_out && !over,
        ),
    ];
    column(Vec::from([state, row(all.into()).gap(8)])).gap(4)
}

/// What the phone has sent, the latest first. Always as high, so that nothing below moves when one comes.
fn texts(now: &Situation) -> Vec<Element<Action>> {
    let sent = now.texts_sent.iter().rev();
    let mut sent: Vec<_> = sent
        .map(|one| text(one.to_string()).key(format!("text {}", one.id.0)))
        .collect();
    if sent.is_empty() {
        sent.push(text("No texts from the phone").color(Tone::Muted));
    }
    Vec::from([heading("Texts from the phone"), place(sent, 88).gap(4)])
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
    parts.push(text(format!("Texts on their way: {}", now.texts_waiting)));
    parts.push(text(format!("Phones connected: {}", now.phones)));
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
    // Close to the buttons that set them. With `Only once` the phone takes them away again, for example by a call.
    let set = now.faults.iter().map(|fault| text(fault.to_string()));
    let mut set: Vec<_> = set.collect();
    if set.is_empty() {
        set.push(text("None are set").color(Tone::Muted));
    }
    parts.push(place(set, 88));
    parts.push(tell("No faults", WorldCommand::NoFaults).enabled(!now.faults.is_empty()));
    parts.push(text("For all requests to a device:").color(Tone::Muted));
    let fault = |word: &str, on| half(format!("Fault {word}"), Action::Fault(on));
    let devices = Device::ALL.into_iter();
    parts.extend(pairs(
        devices.map(|device| fault(device.name(), FaultOn::Device(device))),
    ));
    parts.push(text("For one kind of request:").color(Tone::Muted));
    let kinds = RequestKind::ALL.into_iter();
    parts.extend(pairs(
        kinds.map(|kind| fault(kind.name(), FaultOn::Request(kind))),
    ));
    parts
}
