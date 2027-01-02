//! What can be asked of a screen, and what is on it.
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// What a screen can be told to do. The controls understand the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenCommand {
    /// What is on it? Answered with [`ScreenDone::Tree`], or with [`ScreenProblem::TreeTooLong`] if that doesn't fit into a
    /// line of 1 MiB. With the style that is so from about 2800 elements on, and without it from about 8000.
    Tree {
        /// Whether to fill in [`Node::style`].
        style: bool,
    },
    /// Which of the rules for every screen does it break? Answered with [`ScreenDone::Rules`]. The screen judges that
    /// itself, as a tree doesn't say everything: not the scale, and not which text may be cut off.
    Rules,
    /// Writes a picture as PNG. The screen does it itself, as a picture can be longer than a line.
    Screenshot {
        /// Where to, as seen by the screen's program. Best as an absolute path. An old file is replaced.
        file: String,
    },
    /// Taps with a finger.
    Tap(Target),
    /// Types into the field that is ready for it.
    Type {
        /// What.
        text: String,
    },
    /// Presses a key, or the power button. Answered with [`ScreenDone::Pressed`].
    Press(Key),
    /// From now on, this connection gets a [`ScreenReport`] for each tap, text and key. Answered with
    /// [`ScreenDone::Watching`].
    Watch,
}

/// What a watcher is told, in the order it happened, whether by mouse and keys or by a command. For recording: as a
/// [`ScreenCommand`] it does the same again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenReport {
    /// Somebody tapped. With the label, if that alone is enough to find the element again.
    Tapped(Target),
    /// Somebody typed.
    Typed {
        /// What. Not what is in the field now.
        text: String,
    },
    /// Somebody pressed a key that isn't text, or the power button.
    Pressed(Key),
}

impl From<ScreenReport> for ScreenCommand {
    fn from(report: ScreenReport) -> Self {
        match report {
            ScreenReport::Tapped(target) => Self::Tap(target),
            ScreenReport::Typed { text } => Self::Type { text },
            ScreenReport::Pressed(key) => Self::Press(key),
        }
    }
}

/// A key that isn't text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// The power button. Turns the phone off, and is the only way to turn it on. The controls have none.
    Power,
    /// Taps the button that has the focus, or sends off what is in the field.
    Enter,
    /// Takes away the last letter in the field.
    Backspace,
    /// The focus goes to the next thing that can be tapped.
    Tab,
    /// The focus goes to the one before.
    BackTab,
    /// Nothing has the focus any more.
    Escape,
}

impl Key {
    /// All there are.
    pub const ALL: [Self; 6] = [
        Self::Power,
        Self::Enter,
        Self::Backspace,
        Self::Tab,
        Self::BackTab,
        Self::Escape,
    ];

    /// As it is written for people.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Power => "power",
            Self::Enter => "enter",
            Self::Backspace => "backspace",
            Self::Tab => "tab",
            Self::BackTab => "back tab",
            Self::Escape => "escape",
        }
    }
}

/// Where to tap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The element with precisely this label, in its middle or where nothing lies on top of it. There must be exactly
    /// one that can be tapped.
    Label(String),
    /// The same, but only what has this role counts. A text inside a button has one of its own.
    WithRole {
        /// What it is.
        role: Role,
        /// Its whole label.
        label: String,
    },
    /// At a position in pixels, from the top left.
    At {
        /// To the right.
        x: i32,
        /// Down.
        y: i32,
    },
}

/// What a command to a screen has done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // There is one of these at a time, not a list of them.
pub enum ScreenDone {
    /// What is on the screen.
    Tree(Tree),
    /// The rules that are broken. Empty if all is well.
    Rules(Vec<BrokenRule>),
    /// A picture was written.
    Screenshot(Screenshot),
    /// Something was tapped.
    Tapped {
        /// Its label. `None` if nothing was there that can be tapped.
        label: Option<String>,
        /// Where.
        x: i32,
        /// Where.
        y: i32,
    },
    /// Something was typed.
    Typed {
        /// The label of the field.
        into: String,
        /// What is in it now.
        value: String,
    },
    /// A key was pressed.
    Pressed {
        /// Which.
        key: Key,
        /// The label of what it went to: what had the focus, or after `tab` what has it now. `None` if that is nothing.
        on: Option<String>,
    },
    /// Reports come from now on.
    Watching,
}

/// A rule for every screen that is broken, such as that text can be told from its background.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokenRule {
    /// The name of the rule, such as `contrast`.
    pub rule: String,
    /// The label of the element, or else its role.
    pub who: String,
    /// What is wrong, with numbers, so that it can follow `who`: "is cut off".
    pub what: String,
}

/// A picture that was written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    /// The file.
    pub file: String,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
}

/// Why a command to a screen did nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenProblem {
    /// Nothing has this label.
    NoLabel {
        /// The label.
        label: String,
        /// The labels that can be tapped.
        there_are: Vec<String>,
    },
    /// Several have it. Tap by position instead.
    Several {
        /// The label.
        label: String,
        /// Where they are.
        at: Vec<Rect>,
    },
    /// Something has it, but not with the role that was asked for.
    NoRole {
        /// The label.
        label: String,
        /// The role.
        role: Role,
        /// The roles of what has the label.
        there_are: Vec<Role>,
    },
    /// Nothing with this label ever reacts to a tap, for example as it is only text.
    NotTappable {
        /// The label.
        label: String,
    },
    /// It can't be tapped now.
    Disabled {
        /// The label.
        label: String,
    },
    /// Something else lies on top of it.
    Covered {
        /// The label.
        label: String,
        /// The label or role of what lies there.
        by: String,
    },
    /// The position isn't on the screen.
    Outside {
        /// The width of the screen.
        width: u32,
        /// The height of the screen.
        height: u32,
    },
    /// No field is ready to be typed into.
    NoField,
    /// There is no power button here.
    NoPowerButton,
    /// The screen isn't lit, so there is nothing to tap or to type into.
    Off,
    /// The screen shows only that it has no connection to the other program. So there is nothing to tap, to type into or to
    /// turn off.
    NoConnection,
    /// The tree doesn't fit into a line of 1 MiB.
    TreeTooLong {
        /// Whether it was asked for with the style. Without it is far shorter.
        style: bool,
    },
    /// The picture could not be written.
    Write {
        /// The file.
        file: String,
        /// What the system says.
        why: String,
    },
}

/// What is on a screen. Every position and length in it is in pixels of this screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// How many pixels a length of 100 gets, so 150 on the A30. For tests that mean the same on every screen: they name
    /// lengths for 100 %.
    pub scale: u16,
    /// Whether it is lit. If not, it is black, and `root` has no children.
    pub on: bool,
    /// The colours of the theme by their names, such as `accept`. Only if the style was asked for. So a test that names a
    /// colour that isn't there can say so.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub theme: BTreeMap<String, Color>,
    /// Everything. Not deeper than [`Tree::MAX_DEPTH`].
    pub root: Node,
}

impl Tree {
    /// How many elements can lie inside each other. JSON that is deeper can't be read.
    pub const MAX_DEPTH: usize = 50;

    /// All elements, each before those inside it, with its depth. Without calling itself, so depth can't harm.
    pub fn nodes(&self) -> Vec<(usize, &Node)> {
        let mut found = Vec::new();
        let mut open = Vec::from([(0, &self.root)]);
        while let Some((depth, node)) = open.pop() {
            found.push((depth, node));
            open.extend(node.children.iter().rev().map(|child| (depth + 1, child)));
        }
        found
    }

    /// The elements with precisely this label.
    pub fn labelled(&self, label: &str) -> Vec<&Node> {
        self.nodes()
            .into_iter()
            .map(|(_, node)| node)
            .filter(|node| node.label == label)
            .collect()
    }
}

/// The number of an element. Unique in one tree, and means nothing in the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(pub u32);

/// An element on a screen: its meaning, and if asked for, its looks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// Its number.
    pub id: NodeId,
    /// What it is.
    pub role: Role,
    /// What it is called, which for a text or a button is what it says. Empty if it says nothing.
    pub label: String,
    /// What it holds: the text of a field, `true` or `false` of a switch, the number of a slider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Whether it reacts now. Always `true` for what never reacts.
    pub enabled: bool,
    /// Whether what is typed goes here. Not while something lies on top of it.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub focused: bool,
    /// Where it is, as laid out. Parts of it may be cut off or covered.
    pub rect: Rect,
    /// How it looks. Only if asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    /// What is inside, from back to front.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

/// What an element is. Each has one of the same meaning in AccessKit, for screen readers later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The screen itself.
    Window,
    /// Only holds others.
    Group,
    /// Text to read.
    Label,
    /// Text that names what follows.
    Heading,
    /// Can be tapped.
    Button,
    /// Can be on or off.
    Switch,
    /// Can be moved between two ends.
    Slider,
    /// Can be typed into.
    TextField,
    /// A row of similar things.
    List,
    /// One of them.
    ListItem,
    /// A picture. Its label says what it shows.
    Image,
    /// Something urgent.
    Alert,
}

/// A rectangle in pixels of the screen, from its top left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// To the right.
    pub x: i32,
    /// Down.
    pub y: i32,
    /// How wide.
    pub width: u32,
    /// How high.
    pub height: u32,
}

impl Rect {
    /// Whether this pixel is inside.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let inside = |at: i32, from: i32, size: u32| {
            let along = i64::from(at) - i64::from(from);
            (0..i64::from(size)).contains(&along)
        };
        inside(x, self.x, self.width) && inside(y, self.y, self.height)
    }

    /// The pixel in the middle.
    pub fn middle(&self) -> (i32, i32) {
        let half = |from: i32, size: u32| from.saturating_add_unsigned(size / 2);
        (half(self.x, self.width), half(self.y, self.height))
    }
}

/// How an element looks, after layout and theme are worked out. Lengths are in pixels of the screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Style {
    /// The colour of its text or sign. `None` if it has none.
    pub color: Option<Paint>,
    /// What it is filled with. `None` if one can see through.
    pub background: Option<Paint>,
    /// What lies behind its text in the end, its own or that of an element below. To check that it can be read.
    pub behind: Option<Color>,
    /// The name of the font. `None` without text.
    pub font: Option<String>,
    /// The size of the font. `None` without text.
    pub font_size: Option<u32>,
    /// How bold, from 100 to 900, 400 being normal. `None` without text.
    pub font_weight: Option<u16>,
    /// The line around it.
    pub border: Option<Border>,
    /// How round the corners are.
    pub radius: u32,
    /// The space between its edge and what is inside: top, right, bottom, left.
    pub padding: [u32; 4],
    /// How much can be seen, from 0 to 255. Includes that of the elements around it.
    pub opacity: u8,
    /// The part that isn't cut off by the elements around it. `None` if nothing is left.
    pub visible: Option<Rect>,
    /// Whether its text is longer than its place.
    pub text_cut_off: bool,
    /// Elements that lie on top of it, at least partly. Those inside it don't count.
    pub covered_by: Vec<NodeId>,
}

/// A line around something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Border {
    /// How thick.
    pub width: u32,
    /// Its colour.
    pub paint: Paint,
}

/// A colour, and where it comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paint {
    /// The colour itself.
    pub color: Color,
    /// Its name in the theme, such as `accept`. `None` if it isn't from the theme. Tests should compare this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

/// A colour. As text `#rrggbb`, or `#rrggbbaa` if one can see through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[allow(missing_docs)] // Red, green, blue, and alpha: 255 hides what is behind.
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// One that hides what is behind.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// From `#rrggbb` or `#rrggbbaa`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        // Otherwise `from_str_radix` would take a sign.
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(digits, 16).ok()?;
        let [r, g, b, a] = match digits.len() {
            6 => (n << 8 | 0xff).to_be_bytes(),
            8 => n.to_be_bytes(),
            _ => return None,
        };
        Some(Self { r, g, b, a })
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)?;
        if self.a < 255 {
            write!(f, "{:02x}", self.a)
        } else {
            Ok(())
        }
    }
}

impl TryFrom<String> for Color {
    type Error = &'static str;
    fn try_from(text: String) -> Result<Self, &'static str> {
        Self::from_hex(&text).ok_or("a colour looks like #rrggbb or #rrggbbaa")
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        alloc::format!("{color}")
    }
}

impl fmt::Display for ScreenDone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree(tree) => write!(f, "{tree}"),
            Self::Rules(broken) if broken.is_empty() => f.write_str("no rule is broken"),
            Self::Rules(broken) => {
                for (n, rule) in broken.iter().enumerate() {
                    write!(f, "{}{rule}", if n > 0 { "\n" } else { "" })?;
                }
                Ok(())
            }
            Self::Screenshot(Screenshot {
                file,
                width,
                height,
            }) => write!(f, "{file}: {width}x{height}"),
            Self::Tapped {
                label: Some(label),
                x,
                y,
            } => write!(f, "tapped \"{label}\" at {x},{y}"),
            Self::Tapped { label: None, x, y } => {
                write!(f, "tapped at {x},{y}, where nothing can be tapped")
            }
            Self::Typed { into, value } => write!(f, "\"{into}\" holds \"{value}\" now"),
            Self::Pressed { key, on: Some(on) } => write!(f, "pressed {} on \"{on}\"", key.name()),
            Self::Pressed {
                key: Key::Power, ..
            } => f.write_str("pressed power"),
            Self::Pressed { key, on: None } => {
                write!(f, "pressed {}, and nothing has the focus", key.name())
            }
            Self::Watching => f.write_str("watching"),
        }
    }
}

impl fmt::Display for BrokenRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: \"{}\" {}", self.rule, self.who, self.what)
    }
}

/// The meaning, one element in each line. The looks are only in the JSON.
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "screen {}x{}, {} %", self.width, self.height, self.scale)?;
        if !self.on {
            return f.write_str(", off");
        }
        for (depth, node) in self.nodes() {
            let Rect {
                x,
                y,
                width,
                height,
            } = node.rect;
            write!(f, "\n{:1$}{2:?}", "", depth * 2, node.role)?;
            if !node.label.is_empty() {
                write!(f, " {:?}", node.label)?;
            }
            if let Some(value) = &node.value {
                write!(f, " = {value:?}")?;
            }
            write!(f, " at {x},{y} {width}x{height}")?;
            f.write_str(if node.enabled { "" } else { ", disabled" })?;
            f.write_str(if node.focused { ", focused" } else { "" })?;
        }
        Ok(())
    }
}

impl fmt::Display for ScreenProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLabel { label, there_are } if there_are.is_empty() => {
                write!(
                    f,
                    "nothing is called \"{label}\", and nothing can be tapped"
                )
            }
            Self::NoLabel { label, there_are } => {
                write!(
                    f,
                    "nothing is called \"{label}\", only \"{}\"",
                    there_are.join("\", \"")
                )
            }
            Self::Several { label, at } => {
                write!(
                    f,
                    "{} elements are called \"{label}\", tap one by its position:",
                    at.len()
                )?;
                for rect in at {
                    let (x, y) = rect.middle();
                    write!(f, " {x},{y}")?;
                }
                Ok(())
            }
            Self::NoRole {
                label,
                role,
                there_are,
            } => {
                write!(f, "\"{label}\" has the role {there_are:?}, not {role:?}")
            }
            Self::NotTappable { label } => write!(
                f,
                "\"{label}\" is there, but isn't something that can be tapped. A tap by position is possible"
            ),
            Self::Disabled { label } => write!(f, "\"{label}\" is disabled"),
            Self::Covered { label, by } => write!(f, "\"{label}\" is covered by \"{by}\""),
            Self::Outside { width, height } => {
                write!(f, "that is outside the screen, which is {width}x{height}")
            }
            Self::NoField => f.write_str("no field is ready to be typed into"),
            Self::NoPowerButton => f.write_str("there is no power button here"),
            Self::Off => f.write_str("the screen is off"),
            Self::NoConnection => f.write_str("the screen has no connection"),
            Self::TreeTooLong { style: true } => f.write_str(
                "there is too much on the screen: the tree with style is longer than 1 MiB. Ask for the tree without style, \
                 the rules or a screenshot",
            ),
            Self::TreeTooLong { style: false } => f.write_str(
                "there is too much on the screen: the tree is longer than 1 MiB. Ask for the rules or a screenshot",
            ),
            Self::Write { file, why } => write!(f, "can't write {file}: {why}"),
        }
    }
}
