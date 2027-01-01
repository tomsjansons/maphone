//! Colours by name.
use sim_api::Color;

/// The name of a colour in a theme. It says what the colour is for, not what it looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)] // The names say it.
pub enum Tone {
    Background,
    /// Something that lies on the background, such as a dialog or a bar.
    Surface,
    Text,
    /// Less important text.
    Muted,
    Button,
    OnButton,
    /// Yes, go on: answer a call.
    Accept,
    OnAccept,
    /// Careful: hang up, delete.
    Danger,
    OnDanger,
    Disabled,
    OnDisabled,
    Field,
    Line,
    /// Around what is typed into.
    Focus,
    /// Darkens what lies below a dialog.
    Scrim,
    /// A screen that isn't lit.
    Off,
}

impl Tone {
    /// All of them, in their order.
    pub const ALL: [Self; 17] = [
        Self::Background,
        Self::Surface,
        Self::Text,
        Self::Muted,
        Self::Button,
        Self::OnButton,
        Self::Accept,
        Self::OnAccept,
        Self::Danger,
        Self::OnDanger,
        Self::Disabled,
        Self::OnDisabled,
        Self::Field,
        Self::Line,
        Self::Focus,
        Self::Scrim,
        Self::Off,
    ];

    /// As it is written in a scenario and in a described tree.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Surface => "surface",
            Self::Text => "text",
            Self::Muted => "muted",
            Self::Button => "button",
            Self::OnButton => "on_button",
            Self::Accept => "accept",
            Self::OnAccept => "on_accept",
            Self::Danger => "danger",
            Self::OnDanger => "on_danger",
            Self::Disabled => "disabled",
            Self::OnDisabled => "on_disabled",
            Self::Field => "field",
            Self::Line => "line",
            Self::Focus => "focus",
            Self::Scrim => "scrim",
            Self::Off => "off",
        }
    }

    /// The colour with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tone| tone.name() == name)
    }

    /// The colour for text on top of this one.
    pub const fn on(self) -> Self {
        match self {
            Self::Button => Self::OnButton,
            Self::Accept => Self::OnAccept,
            Self::Danger => Self::OnDanger,
            Self::Disabled => Self::OnDisabled,
            _ => Self::Text,
        }
    }
}

/// A colour for each name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    colors: [Color; Tone::ALL.len()],
}

const fn hex(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::rgb(r, g, b)
}

const SCRIM: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 0x99,
};

impl Theme {
    /// For the day.
    pub const LIGHT: Self = Self {
        colors: [
            hex(0xf3f4f6),
            hex(0xffffff),
            hex(0x15181c),
            hex(0x555c65),
            hex(0xd9dde3),
            hex(0x15181c),
            hex(0x1a7f37),
            hex(0xffffff),
            hex(0xc62828),
            hex(0xffffff),
            hex(0xe3e5e9),
            hex(0x5c626a),
            hex(0xffffff),
            hex(0x7c838c),
            hex(0x1d5fd1),
            SCRIM,
            hex(0x000000),
        ],
    };

    /// For the night.
    pub const DARK: Self = Self {
        colors: [
            hex(0x101214),
            hex(0x1c1f23),
            hex(0xf1f3f5),
            hex(0xa5adb6),
            hex(0x333941),
            hex(0xf1f3f5),
            hex(0x1f7f35),
            hex(0xffffff),
            hex(0xc93030),
            hex(0xffffff),
            hex(0x2a2e33),
            hex(0x9aa1a9),
            hex(0x1c1f23),
            hex(0x6b737c),
            hex(0x7fb0ff),
            SCRIM,
            hex(0x000000),
        ],
    };

    /// The colour with this name.
    pub fn color(&self, tone: Tone) -> Color {
        // The index is always in the array, as it is as long as `ALL`.
        self.colors
            .get(tone as usize)
            .copied()
            .unwrap_or(Color::rgb(0, 0, 0))
    }

    /// The same with another colour for one name.
    #[must_use]
    pub fn with(mut self, tone: Tone, color: Color) -> Self {
        if let Some(old) = self.colors.get_mut(tone as usize) {
            *old = color;
        }
        self
    }
}
