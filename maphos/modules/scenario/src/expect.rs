//! What a screen should be like, and what it is like instead.
use crate::closest::closest;
use crate::find::{Named, describe, list, several};
use crate::words::Quoted;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use sim_api::{BrokenRule, Color, Node, Paint, ScreenCommand, Style, Tree};

/// What is expected of a screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    /// Whether the screen is lit.
    Lit(bool),
    /// No rule for every screen is broken.
    Rules,
    /// Whether something with this label is there.
    Text {
        /// What.
        what: Named,
        /// Whether it should be there.
        there: bool,
    },
    /// An element is like this. If several can be meant, all of them have to be.
    Element {
        /// Which.
        which: Named,
        /// What it should be like.
        check: Check,
    },
}

/// What an element should be like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// It reacts.
    Enabled,
    /// It doesn't react now.
    Disabled,
    /// What is typed goes there.
    Focused,
    /// A colour.
    Paint {
        /// Of what.
        of: Paints,
        /// Whether it should be this one, or any other.
        same: bool,
        /// Which.
        shade: Shade,
    },
    /// A number. Lengths are those of a screen with 100 %, so they are the same on every screen.
    Number {
        /// Of what.
        of: Length,
        /// How to compare.
        is: Comparison,
        /// With what.
        than: i64,
    },
    /// A text.
    Words {
        /// Which.
        of: Words,
        /// Whether it should be this one, or any other.
        same: bool,
        /// The text.
        text: String,
    },
}

/// What has a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paints {
    /// What one sees first: what it is filled with, or else its text.
    Whole,
    /// What it is filled with.
    Background,
    /// Its text or sign.
    Text,
    /// The line around it.
    Border,
}

/// A colour to compare with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shade {
    /// The one with this name in the theme, whatever it looks like.
    Theme(String),
    /// This one, wherever it comes from.
    Exactly(Color),
}

/// What can be counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it. They are those of `sim_api`.
pub enum Length {
    Width,
    Height,
    X,
    Y,
    FontSize,
    FontWeight,
    Radius,
    BorderWidth,
    Opacity,
}

/// Which text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    /// What it holds.
    Value,
    /// The name of its font.
    Font,
}

/// How to compare numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Comparison {
    Equal,
    Different,
    AtLeast,
    AtMost,
    More,
    Less,
}

pub(crate) const PAINTS: [(&str, Paints); 4] = [
    ("color", Paints::Whole),
    ("background", Paints::Background),
    ("text_color", Paints::Text),
    ("border_color", Paints::Border),
];

pub(crate) const LENGTHS: [(&str, Length); 9] = [
    ("width", Length::Width),
    ("height", Length::Height),
    ("x", Length::X),
    ("y", Length::Y),
    ("font_size", Length::FontSize),
    ("font_weight", Length::FontWeight),
    ("radius", Length::Radius),
    ("border_width", Length::BorderWidth),
    ("opacity", Length::Opacity),
];

pub(crate) const WORDS: [(&str, Words); 2] = [("value", Words::Value), ("font", Words::Font)];

pub(crate) const COMPARISONS: [(&str, Comparison); 6] = [
    ("=", Comparison::Equal),
    ("!=", Comparison::Different),
    (">=", Comparison::AtLeast),
    ("<=", Comparison::AtMost),
    (">", Comparison::More),
    ("<", Comparison::Less),
];

/// How many colours of the theme are named when one isn't there.
const MOST_NAMES: usize = 3;

/// A screen isn't as expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    /// What was expected, as in the scenario.
    pub expected: String,
    /// What is there instead.
    pub instead: String,
    /// The labels that are the most like the one that isn't there, the best first.
    pub closest: Vec<String>,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected {}, but {}", self.expected, self.instead)?;
        for (n, label) in self.closest.iter().enumerate() {
            let before = if n == 0 { ". The closest: " } else { ", " };
            write!(f, "{before}{}", Quoted(label))?;
        }
        Ok(())
    }
}

impl Expect {
    /// What to ask the screen, so that [`Expect::judge`] or [`Expect::judge_rules`] can tell.
    pub fn question(&self) -> ScreenCommand {
        match self {
            Self::Rules => ScreenCommand::Rules,
            // Also for what needs no style: only that says what can be seen.
            _ => ScreenCommand::Tree { style: true },
        }
    }

    /// Whether the screen is like this. What can't be seen counts as not there, so the tree needs its style. Rules can't be judged
    /// by a tree, so they fail here.
    pub fn judge(&self, tree: &Tree) -> Result<(), Mismatch> {
        match self {
            Self::Lit(lit) if tree.on == *lit => Ok(()),
            Self::Lit(_) => {
                Err(self.but(format!("the screen is {}", crate::command::on_off(tree.on))))
            }
            Self::Rules => Err(self.but("a tree doesn't say that".into())),
            // Nobody could tell then whether a text is hidden, and `not` would pass.
            Self::Text { .. } | Self::Element { .. } if no_style(tree) => Err(self
                .but("the tree came without its style, so it doesn't say what can be seen".into())),
            Self::Text { what, there } => match (what.seen(tree).as_slice(), there) {
                ([_, ..], true) | ([], false) => Ok(()),
                ([], true) => Err(self.not_there(tree, what)),
                (found, false) => Err(self.but(format!("it is there: {}", list(found)))),
            },
            Self::Element { which, check } => match check.unknown_name(tree) {
                Some(why) => Err(self.but(why)),
                None => self.all_are(tree, which, check),
            },
        }
    }

    /// Several elements can be meant. If all are so, or none, it doesn't matter which one. Otherwise it has to be said.
    fn all_are(&self, tree: &Tree, which: &Named, check: &Check) -> Result<(), Mismatch> {
        let found = which.seen(tree);
        let scale = tree.scale;
        let judged: Vec<Result<(), String>> =
            found.iter().map(|node| check.judge(node, scale)).collect();
        if found.is_empty() {
            return Err(self.not_there(tree, which));
        }
        if judged.iter().all(Result::is_ok) {
            return Ok(());
        }
        if let [Err(why)] = judged.as_slice() {
            return Err(self.but(format!("it {why}")));
        }
        let each: Vec<String> = found
            .iter()
            .zip(&judged)
            .map(|(node, judged)| {
                let why = judged.as_ref().err().map_or("is so", String::as_str);
                format!("{} {why}", describe(node))
            })
            .collect();
        let each = several(&each, "; ");
        let count = found.len();
        Err(self.but(if judged.iter().all(Result::is_err) {
            format!("none of the {count} elements called that is so: {each}")
        } else {
            format!(
                "it isn't clear which of the {count} elements called that is meant: {each}. \
                 Say what it is, such as button {}",
                Quoted(&which.label)
            )
        }))
    }

    /// Whether these broken rules are as expected. Everything but [`Expect::Rules`] fails here.
    pub fn judge_rules(&self, broken: &[BrokenRule]) -> Result<(), Mismatch> {
        match self {
            Self::Rules if broken.is_empty() => Ok(()),
            Self::Rules => {
                let all: Vec<String> = broken.iter().map(ToString::to_string).collect();
                let count = if all.len() == 1 {
                    "1 is broken".into()
                } else {
                    format!("{} are broken", all.len())
                };
                Err(self.but(format!("{count}: {}", several(&all, "; "))))
            }
            _ => Err(self.but("rules don't say that".into())),
        }
    }

    fn but(&self, instead: String) -> Mismatch {
        Mismatch {
            expected: self.to_string(),
            instead,
            closest: Vec::new(),
        }
    }

    fn not_there(&self, tree: &Tree, what: &Named) -> Mismatch {
        let (why, closest) = what.why_not(tree);
        Mismatch {
            closest,
            ..self.but(why)
        }
    }
}

fn no_style(tree: &Tree) -> bool {
    let nodes = tree.nodes();
    tree.on && nodes.iter().any(|(_, node)| node.style.is_none())
}

/// A length at 100 % in pixels of the screen, rounded as `ui` does it.
fn pixels(length: i64, scale: u16) -> i64 {
    let exact = length.saturating_mul(scale.into());
    exact.saturating_add(50).div_euclid(100)
}

impl Check {
    /// Why the theme can't be asked for this colour, to follow "but". A name that isn't there is a mistake in the test, and with
    /// `!=` it would always be so.
    fn unknown_name(&self, tree: &Tree) -> Option<String> {
        let Self::Paint {
            shade: Shade::Theme(name),
            ..
        } = self
        else {
            return None;
        };
        if !tree.on || tree.theme.contains_key(name) {
            return None;
        }
        let names = tree.theme.keys().map(String::as_str);
        let names = closest(name, names, MOST_NAMES);
        if names.is_empty() {
            return Some("this screen told no names of its theme".into());
        }
        let names = names.join(", theme.");
        Some(format!(
            "the theme has no colour {name}. The closest: theme.{names}"
        ))
    }

    /// The error says what it is instead, and can follow "it".
    fn judge(&self, node: &Node, scale: u16) -> Result<(), String> {
        let style = || {
            let missing = || String::from("came without its style");
            node.style.as_ref().ok_or_else(missing)
        };
        let instead = match self {
            Self::Enabled if node.enabled => return Ok(()),
            Self::Enabled => "is disabled".into(),
            Self::Disabled if !node.enabled => return Ok(()),
            Self::Disabled => "is enabled".into(),
            Self::Focused if node.focused => return Ok(()),
            Self::Focused => "isn't focused".into(),
            Self::Paint { of, same, shade } => {
                let paint = of.get(style()?);
                match paint {
                    // Also for `!=`: a colour that isn't there is no other colour.
                    None => "has none".into(),
                    Some(paint) if shade.is(paint) == *same => return Ok(()),
                    Some(Paint {
                        color,
                        theme: Some(name),
                    }) => format!("has theme.{name}, which is {color}"),
                    Some(Paint { color, theme: None }) => {
                        format!("has {color}, which isn't from the theme")
                    }
                }
            }
            Self::Number { of, is, than } => match of.get(node, style)? {
                None => "has none".into(),
                Some(got) => {
                    let scale = if of.grows() { scale } else { 100 };
                    let than = pixels(*than, scale);
                    if is.holds(got, than) {
                        return Ok(());
                    }
                    match scale {
                        100 => format!("has {got}"),
                        _ => format!("has {got} pixels, and at {scale} % it should be {than}"),
                    }
                }
            },
            Self::Words { of, same, text } => {
                let got = match of {
                    Words::Value => node.value.as_deref(),
                    Words::Font => style()?.font.as_deref(),
                };
                match got {
                    None => "has none".into(),
                    Some(got) if (got == text) == *same => return Ok(()),
                    Some(got) => format!("has {}", Quoted(got)),
                }
            }
        };
        Err(instead)
    }
}

impl Paints {
    fn get(self, style: &Style) -> Option<&Paint> {
        match self {
            Self::Whole => style.background.as_ref().or(style.color.as_ref()),
            Self::Background => style.background.as_ref(),
            Self::Text => style.color.as_ref(),
            Self::Border => style.border.as_ref().map(|border| &border.paint),
        }
    }
}

impl Shade {
    fn is(&self, paint: &Paint) -> bool {
        match self {
            Self::Theme(name) => paint.theme.as_ref() == Some(name),
            Self::Exactly(color) => paint.color == *color,
        }
    }
}

impl Length {
    /// Whether it is larger on a screen with a larger scale.
    fn grows(self) -> bool {
        !matches!(self, Self::FontWeight | Self::Opacity)
    }

    fn get<'a>(
        self,
        node: &Node,
        style: impl Fn() -> Result<&'a Style, String>,
    ) -> Result<Option<i64>, String> {
        let rect = &node.rect;
        Ok(match self {
            Self::Width => Some(rect.width.into()),
            Self::Height => Some(rect.height.into()),
            Self::X => Some(rect.x.into()),
            Self::Y => Some(rect.y.into()),
            Self::FontSize => style()?.font_size.map(Into::into),
            Self::FontWeight => style()?.font_weight.map(Into::into),
            Self::Radius => Some(style()?.radius.into()),
            Self::BorderWidth => Some(style()?.border.as_ref().map_or(0, |b| b.width.into())),
            Self::Opacity => Some(style()?.opacity.into()),
        })
    }
}

impl Comparison {
    fn holds(self, got: i64, than: i64) -> bool {
        match self {
            Self::Equal => got == than,
            Self::Different => got != than,
            Self::AtLeast => got >= than,
            Self::AtMost => got <= than,
            Self::More => got > than,
            Self::Less => got < than,
        }
    }
}

impl fmt::Display for Expect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lit(lit) => f.write_str(crate::command::on_off(*lit)),
            Self::Rules => f.write_str("rules"),
            Self::Text { what, there } => {
                f.write_str(if *there { "" } else { "not " })?;
                write!(f, "{what}")
            }
            Self::Element { which, check } => write!(f, "{which} {check}"),
        }
    }
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use crate::command::word_for;
        let sign = |same: &bool| if *same { "=" } else { "!=" };
        match self {
            Self::Enabled => f.write_str("enabled"),
            Self::Disabled => f.write_str("disabled"),
            Self::Focused => f.write_str("focused"),
            Self::Paint { of, same, shade } => {
                write!(f, "{} {} ", word_for(&PAINTS, of), sign(same))?;
                match shade {
                    Shade::Theme(name) => write!(f, "theme.{name}"),
                    Shade::Exactly(color) => write!(f, "{color}"),
                }
            }
            Self::Number { of, is, than } => {
                let (of, is) = (word_for(&LENGTHS, of), word_for(&COMPARISONS, is));
                write!(f, "{of} {is} {than}")
            }
            Self::Words { of, same, text } => {
                let of = word_for(&WORDS, of);
                write!(f, "{of} {} {}", sign(same), Quoted(text))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    /// Until a tree says its scale, this can't be seen from outside.
    #[test]
    fn lengths_are_those_of_100_percent() {
        assert_eq!(pixels(48, 150), 72);
        assert_eq!(pixels(1, 150), 2);
        assert_eq!(pixels(1, 149), 1);
        assert_eq!(pixels(-10, 300), -30);
        assert_eq!(pixels(7, 100), 7);
        assert_eq!(pixels(i64::MAX, 1000), i64::MAX / 100);

        let node = Node {
            id: sim_api::NodeId(1),
            role: sim_api::Role::Button,
            label: "Answer".into(),
            value: None,
            enabled: true,
            focused: false,
            rect: sim_api::Rect {
                height: 72,
                ..Default::default()
            },
            style: None,
            children: Vec::new(),
        };
        let height = |than| Check::Number {
            of: Length::Height,
            is: Comparison::AtLeast,
            than,
        };
        assert_eq!(height(48).judge(&node, 150), Ok(()));
        let why = height(49).judge(&node, 150).unwrap_err();
        assert_eq!(
            why,
            "has 72 pixels, and at 150 % it should be 74".to_string()
        );
        assert_eq!(height(72).judge(&node, 100), Ok(()));
    }
}
