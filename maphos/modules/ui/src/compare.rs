//! One line of a test: is this element as expected? Only needs the described tree, so it works from another program too.
use crate::theme::Tone;
use alloc::format;
use alloc::string::{String, ToString};
use sim_api::{Node, Paint, Style};

/// What is expected of an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    /// Whether it reacts.
    Enabled(bool),
    /// Whether what is typed goes there.
    Focused(bool),
    /// What it holds.
    Value(String),
    /// The name of a colour in the theme. Not the colour itself, so a new shade breaks no test.
    Color(Part, Tone),
    /// A length in pixels of the screen.
    Length(Length, Comparison, u32),
}

/// What has the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// What one sees first: what it is filled with, or else its text. For `expect "Answer" color = theme.accept`.
    Whole,
    /// What it is filled with.
    Background,
    /// Its text.
    Text,
    /// The line around it.
    Border,
}

/// Which length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Length {
    Width,
    Height,
    FontSize,
    Radius,
}

/// How to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Comparison {
    Equal,
    AtLeast,
    AtMost,
}

/// Whether the element is as expected. If not, says what it is instead. Colours and fonts need a tree with style.
pub fn compare(node: &Node, expect: &Expect) -> Result<(), String> {
    let style = || {
        node.style
            .as_ref()
            .ok_or("the tree was asked for without style")
    };
    let problem = match expect {
        Expect::Enabled(wanted) if node.enabled == *wanted => return Ok(()),
        Expect::Enabled(true) => "is disabled".to_string(),
        Expect::Enabled(false) => "is enabled".to_string(),
        Expect::Focused(wanted) if node.focused == *wanted => return Ok(()),
        Expect::Focused(true) => "has no focus".to_string(),
        Expect::Focused(false) => "has the focus".to_string(),
        Expect::Value(wanted) => match &node.value {
            Some(value) if value == wanted => return Ok(()),
            Some(value) => format!("holds {value:?}, not {wanted:?}"),
            None => format!("holds nothing, not {wanted:?}"),
        },
        Expect::Color(part, tone) => match color(style()?, *part) {
            Some(paint) if paint.theme.as_deref() == Some(tone.name()) => return Ok(()),
            Some(Paint { color, theme }) => {
                let theme = theme.as_deref().unwrap_or("not from the theme");
                format!("has the colour {theme} ({color}), not {}", tone.name())
            }
            None => format!("has no such colour, so not {}", tone.name()),
        },
        Expect::Length(length, comparison, wanted) => {
            let (name, got) = match length {
                Length::Width => ("width", Some(node.rect.width)),
                Length::Height => ("height", Some(node.rect.height)),
                Length::FontSize => ("font size", style()?.font_size),
                Length::Radius => ("radius", Some(style()?.radius)),
            };
            let Some(got) = got else {
                return Err(format!("\"{}\" has no {name}", node.label));
            };
            let (fits, words) = match comparison {
                Comparison::Equal => (got == *wanted, ""),
                Comparison::AtLeast => (got >= *wanted, "at least "),
                Comparison::AtMost => (got <= *wanted, "at most "),
            };
            if fits {
                return Ok(());
            }
            format!("has the {name} {got}, not {words}{wanted}")
        }
    };
    Err(format!("\"{}\" {problem}", node.label))
}

fn color(style: &Style, part: Part) -> Option<&Paint> {
    let border = style.border.as_ref().map(|border| &border.paint);
    match part {
        Part::Whole => style.background.as_ref().or(style.color.as_ref()),
        Part::Background => style.background.as_ref(),
        Part::Text => style.color.as_ref(),
        Part::Border => border,
    }
}
