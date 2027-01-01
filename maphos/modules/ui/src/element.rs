//! What a screen is built of. Lengths are for a scale of 100 %, see [`crate::Screen`].
use crate::theme::Tone;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::Role;

/// How large an element is in one direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// As large as what is inside. Across a parent with [`Align::Stretch`] it is as large as that.
    #[default]
    Fit,
    /// What the others leave. Several share it by these numbers. In a list, which has no end, like `Fit`.
    Fill(u16),
    /// Always this. Less if the parent has no room, which breaks [`crate::Rule::Room`].
    Fixed(u16),
}

/// Where children lie across the direction of their parent. In a stack, in both directions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Align {
    /// As large as the parent.
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

/// Where a line of text lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[allow(missing_docs)] // The names say it.
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
pub(crate) enum Kind<A> {
    Column,
    Row,
    Stack,
    List,
    Spacer,
    Text(String),
    Button {
        label: String,
        action: A,
    },
    Field {
        label: String,
        value: String,
        change: fn(String) -> A,
        submit: Option<A>,
    },
}

/// One element, with those inside it. `A` is what the owner of the tree wants to hear when something is tapped.
#[derive(Clone, Debug)]
pub struct Element<A> {
    pub(crate) kind: Kind<A>,
    pub(crate) children: Vec<Element<A>>,
    pub(crate) key: Option<String>,
    pub(crate) role: Option<Role>,
    pub(crate) label: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) enabled: bool,
    pub(crate) width: Size,
    pub(crate) height: Size,
    pub(crate) align: Align,
    pub(crate) gap: u16,
    /// Top, right, bottom, left.
    pub(crate) padding: [u16; 4],
    pub(crate) fill: Option<Tone>,
    pub(crate) color: Option<Tone>,
    pub(crate) border: Option<(u16, Tone)>,
    pub(crate) radius: u16,
    pub(crate) opacity: u8,
    pub(crate) text_size: u16,
    pub(crate) weight: u16,
    pub(crate) text_align: TextAlign,
    pub(crate) lines: u16,
    pub(crate) may_cut: bool,
}

fn element<A>(kind: Kind<A>, children: Vec<Element<A>>) -> Element<A> {
    Element {
        kind,
        children,
        key: None,
        role: None,
        label: None,
        value: None,
        enabled: true,
        width: Size::Fit,
        height: Size::Fit,
        align: Align::Stretch,
        gap: 0,
        padding: [0; 4],
        fill: None,
        color: None,
        border: None,
        radius: 0,
        opacity: 255,
        text_size: 16,
        weight: 400,
        text_align: TextAlign::Left,
        lines: u16::MAX,
        may_cut: false,
    }
}

/// From top to bottom.
pub fn column<A>(children: Vec<Element<A>>) -> Element<A> {
    element(Kind::Column, children)
}

/// From left to right. In the middle across, unless [`Element::align`] says otherwise.
pub fn row<A>(children: Vec<Element<A>>) -> Element<A> {
    element(Kind::Row, children).align(Align::Center)
}

/// On top of each other, the last one on top. What has a [`Element::fill`] stops taps to those below.
pub fn stack<A>(children: Vec<Element<A>>) -> Element<A> {
    element(Kind::Stack, children)
}

/// From top to bottom, and can be scrolled. Takes the room that is left, unless told otherwise.
pub fn list<A>(children: Vec<Element<A>>) -> Element<A> {
    element(Kind::List, children).height(Size::Fill(1))
}

/// Nothing. Along its parent it takes what the others leave, and across it nothing.
pub fn spacer<A>() -> Element<A> {
    element(Kind::Spacer, Vec::new())
}

/// Text to read. Long lines are broken.
pub fn text<A>(text: impl Into<String>) -> Element<A> {
    element(Kind::Text(text.into()), Vec::new())
}

/// Text that names what follows. Large and bold.
pub fn heading<A>(words: impl Into<String>) -> Element<A> {
    text(words).role(Role::Heading).text_size(24).weight(700)
}

/// Can be tapped, and then gives the owner `action`. At least as large as a finger.
pub fn button<A>(label: impl Into<String>, action: A) -> Element<A> {
    let label = label.into();
    Element {
        text_align: TextAlign::Center,
        ..element(Kind::Button { label, action }, Vec::new())
    }
    .fill(Tone::Button)
    .radius(12)
    .weight(600)
    .padding(12, 16)
}

/// The same with something else than its label inside. One can tap it by the label all the same.
pub fn button_with<A>(label: impl Into<String>, inside: Element<A>, action: A) -> Element<A> {
    let mut button = button(label, action);
    button.children.push(inside);
    button
}

/// One line that can be typed into. Shows its label while it is empty. `change` gets the whole new value. The owner
/// keeps it, and builds the field with it the next time.
pub fn field<A>(
    label: impl Into<String>,
    value: impl Into<String>,
    change: fn(String) -> A,
) -> Element<A> {
    let kind = Kind::Field {
        label: label.into(),
        value: value.into(),
        change,
        submit: None,
    };
    element(kind, Vec::new())
        .fill(Tone::Field)
        .border(1, Tone::Line)
        .radius(8)
        .padding(12, 12)
}

impl<A> Element<A> {
    /// Its identity among its siblings. Needed for lists and for things that come and go, so that focus and
    /// scrolling stay with them. Buttons and fields have their label as key if there is no other.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// What it is, if not what it usually is. So a button with a value can be a switch.
    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// What it is called, if not what it says.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// What it holds, for a switch or the like. A field has its own.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Whether it can be tapped now. Only for what can be tapped at all.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Given to the owner when Enter is pressed in this field.
    pub fn submit(mut self, action: A) -> Self {
        if let Kind::Field { submit, .. } = &mut self.kind {
            *submit = Some(action);
        }
        self
    }

    /// How wide.
    pub fn width(mut self, width: Size) -> Self {
        self.width = width;
        self
    }

    /// How high.
    pub fn height(mut self, height: Size) -> Self {
        self.height = height;
        self
    }

    /// Takes the room that is left in both directions.
    pub fn grow(self) -> Self {
        self.width(Size::Fill(1)).height(Size::Fill(1))
    }

    /// Where its children lie.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Space between its children.
    pub fn gap(mut self, gap: u16) -> Self {
        self.gap = gap;
        self
    }

    /// Space inside its edge: above and below, left and right.
    pub fn padding(mut self, vertical: u16, horizontal: u16) -> Self {
        self.padding = [vertical, horizontal, vertical, horizontal];
        self
    }

    /// What it is filled with. Text inside gets the colour that belongs to it.
    pub fn fill(mut self, tone: Tone) -> Self {
        self.fill = Some(tone);
        self
    }

    /// The colour of its text.
    pub fn color(mut self, tone: Tone) -> Self {
        self.color = Some(tone);
        self
    }

    /// A line around it, inside its edge.
    pub fn border(mut self, width: u16, tone: Tone) -> Self {
        self.border = Some((width, tone));
        self
    }

    /// How round its corners are. At most half of its shorter side.
    pub fn radius(mut self, radius: u16) -> Self {
        self.radius = radius;
        self
    }

    /// How much of it can be seen, from 0 to 255. With 0 it can't be tapped either.
    pub fn opacity(mut self, opacity: u8) -> Self {
        self.opacity = opacity;
        self
    }

    /// The size of its text.
    pub fn text_size(mut self, size: u16) -> Self {
        self.text_size = size;
        self
    }

    /// How bold its text is, from 100 to 900.
    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = weight.clamp(100, 900);
        self
    }

    /// Where the lines of its text lie.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.text_align = align;
        self
    }

    /// At most this many lines. Longer text ends with "…", and that breaks no rule.
    pub fn shorten(mut self, lines: u16) -> Self {
        self.lines = lines.max(1);
        self.may_cut = true;
        self
    }
}
