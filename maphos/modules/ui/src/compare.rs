//! One line of a test: is this element as expected? Only needs the described tree, so it works from another program too.
use crate::theme::Tone;
use alloc::format;
use alloc::string::{String, ToString};
use sim_api::{Node, Paint, Style, Tree};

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
    /// A length for a scale of 100 %, so that it means the same on every screen.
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

/// Whether an element of this tree is as expected. If not, says what it is instead. Colours and fonts need a tree with
/// style.
pub fn compare(tree: &Tree, node: &Node, expect: &Expect) -> Result<(), String> {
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
            // Rounded as in layout, so what was asked for there is what is found here.
            let scale = u64::from(tree.scale.max(1));
            let pixels = (u64::from(*wanted) * scale + 50) / 100;
            let (fits, words) = match comparison {
                Comparison::Equal => (u64::from(got) == pixels, ""),
                Comparison::AtLeast => (u64::from(got) >= pixels, "at least "),
                Comparison::AtMost => (u64::from(got) <= pixels, "at most "),
            };
            if fits {
                return Ok(());
            }
            let tenths = u64::from(got) * 1000 / scale;
            let (whole, tenth) = (tenths / 10, tenths % 10);
            let rest = if tenth == 0 {
                String::new()
            } else {
                format!(".{tenth}")
            };
            format!("has the {name} {whole}{rest} ({got} pixels), not {words}{wanted}")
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
