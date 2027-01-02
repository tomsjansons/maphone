//! Made-up screens to test with.
use ui::*;

/// What these screens want to hear of.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Not each test file uses all.
pub enum Action {
    Answer,
    Refuse,
    Open(usize),
    Write(String),
    Send,
}

/// Somebody calls.
#[allow(dead_code)]
pub fn call() -> Element<Action> {
    column(vec![
        row(vec![
            text("09:30"),
            spacer(),
            text("80 %").color(Tone::Muted),
        ]),
        spacer(),
        heading("Jānis Bērziņš")
            .text_size(32)
            .text_align(TextAlign::Center),
        text("+999 00 000 004")
            .color(Tone::Muted)
            .text_align(TextAlign::Center),
        spacer(),
        row(vec![
            button("Refuse", Action::Refuse)
                .fill(Tone::Danger)
                .width(Size::Fill(1)),
            button("Answer", Action::Answer)
                .fill(Tone::Accept)
                .width(Size::Fill(1)),
        ])
        .gap(16),
    ])
    .padding(16, 16)
    .gap(8)
}

/// Texts, more than fit, and a field to answer.
#[allow(dead_code)]
pub fn texts(written: &str) -> Element<Action> {
    let entry = |number: usize| {
        let inside = column(vec![
            text(format!("Nr. {number}")).weight(600),
            text("Kad būsi mājās? Es nopirku maizi un pienu, bet aizmirsu sviestu.").shorten(1),
        ]);
        button_with(format!("Text {number}"), inside, Action::Open(number))
            .fill(Tone::Surface)
            .border(1, Tone::Line)
    };
    column(vec![
        heading("Texts"),
        list((1..=30).map(entry).collect()).gap(8).key("texts"),
        row(vec![
            field("Message", written, Action::Write)
                .submit(Action::Send)
                .width(Size::Fill(1)),
            button("Send", Action::Send).enabled(!written.is_empty()),
        ])
        .gap(8),
    ])
    .padding(16, 16)
    .gap(12)
}
