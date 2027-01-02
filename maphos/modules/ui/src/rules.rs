//! What must hold for every screen, whatever it shows.
use crate::frame::{Frame, number};
use crate::layout::Item;
use crate::reach::View;
use crate::{draw, theme::Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use sim_api::{BrokenRule, Color, NodeId};

/// The least width and height of something that can be tapped, for a scale of 100 %. About 7 to 8 mm.
pub const FINGER: u16 = 48;

/// What must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// Text can be told from what is behind it: 4.5 to 1, or 3 to 1 from size 24. Measured as in WCAG 2.
    Contrast,
    /// What can be tapped is at least as large as [`FINGER`].
    Finger,
    /// No text is cut off, unless on purpose with [`crate::Element::shorten`].
    CutOff,
    /// Everything lies on the screen, or can be scrolled there.
    Outside,
    /// Everything gets the room it asks for.
    Room,
    /// At most [`sim_api::Tree::MAX_DEPTH`] elements lie inside each other. Deeper ones are left out.
    Depth,
}

impl Rule {
    /// As it is written for people, and in `sim-api`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Contrast => "contrast",
            Self::Finger => "finger",
            Self::CutOff => "cut_off",
            Self::Outside => "outside",
            Self::Room => "room",
            Self::Depth => "depth",
        }
    }
}

/// A rule that is broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Which one.
    pub rule: Rule,
    /// By whom. The number is the one in [`Frame::tree`] of the same frame.
    pub node: NodeId,
    /// Its label, or else its role.
    pub who: String,
    /// What is wrong, with numbers.
    pub what: String,
}

impl From<Violation> for BrokenRule {
    fn from(violation: Violation) -> Self {
        Self {
            rule: violation.rule.name().into(),
            who: violation.who,
            what: violation.what,
        }
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\" {}", self.who, self.what)
    }
}

impl<A> Frame<A> {
    /// All rules that this screen breaks. Each element is listed once for each rule. What can't be seen at all
    /// breaks no rule.
    pub fn violations(&self) -> Vec<Violation> {
        let mut found = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            for rule in [
                Rule::Contrast,
                Rule::Finger,
                Rule::CutOff,
                Rule::Outside,
                Rule::Room,
                Rule::Depth,
            ] {
                let what = if item.opacity == 0 {
                    None
                } else {
                    self.broken(rule, index, item)
                };
                if let Some(what) = what {
                    found.push(Violation {
                        rule,
                        node: number(index),
                        who: item.called(),
                        what,
                    });
                }
            }
        }
        found
    }

    /// Of five points of its text. Under something else it needn't be read, so these points don't count.
    fn worst_contrast(
        &self,
        index: usize,
        item: &Item<A>,
        color: Color,
        view: &View,
    ) -> Option<u32> {
        let area = self.text_area(index, view)?;
        let (right, bottom) = (area.right() - 1, area.bottom() - 1);
        let points = [
            area.middle(),
            (area.x, area.y),
            (right, area.y),
            (area.x, bottom),
            (right, bottom),
        ];
        let there = self.within(area, view);
        let read = points
            .into_iter()
            .filter(|(x, y)| !self.hidden(item, *x, *y, view, &there));
        read.map(|(x, y)| {
            let behind = self.behind(index, x, y, view, &there);
            contrast(draw::blend(behind, color), behind)
        })
        .min()
    }

    fn broken(&self, rule: Rule, index: usize, item: &Item<A>) -> Option<String> {
        let (w, h) = (item.area.w, item.area.h);
        match rule {
            Rule::Contrast => {
                let text = item.text.as_ref()?;
                let color = draw::faded(self.screen.theme.color(text.tone), item.opacity);
                let now = self.worst_contrast(index, item, color, &View::default());
                // Also where it is after scrolling there.
                let later = item.in_list.then(|| self.look(index));
                let later = later.and_then(|view| self.worst_contrast(index, item, color, &view));
                let worst = now.into_iter().chain(later).min()?;
                let large = text.size >= self.screen.px(24).unsigned_abs();
                let least = if large { 300 } else { 450 };
                let show = |n: u32| format!("{}.{:02}", n / 100, n % 100);
                (worst < least).then(|| {
                    format!(
                        "is hard to read: contrast {}, needs {}",
                        show(worst),
                        show(least)
                    )
                })
            }
            Rule::Finger => {
                let least = self.screen.px(FINGER);
                (item.reacts() && (w < least || h < least))
                    .then(|| format!("is too small for a finger: {w}x{h}, needs {least}x{least}"))
            }
            Rule::CutOff => {
                let text = item.text.as_ref()?;
                (text.cut && !text.may_cut).then(|| {
                    format!(
                        "is cut off: {}x{} is too small for its text",
                        text.area.w, text.area.h
                    )
                })
            }
            Rule::Outside => {
                let screen = self.items.first()?.area;
                (!item.in_list && !screen.holds(item.area)).then(|| {
                    format!(
                        "lies outside the screen, at {},{} {w}x{h}",
                        item.area.x, item.area.y
                    )
                })
            }
            Rule::Room => item
                .squeezed
                .then(|| format!("has no room: it got {w}x{h}, and needs more")),
            Rule::Depth => item
                .too_deep
                .then(|| "has children that are too deep, so they are left out".into()),
        }
    }
}

/// How well two colours can be told apart, from 100 to 2100. As in WCAG 2, times 100.
pub(crate) fn contrast(one: Color, other: Color) -> u32 {
    let (one, other) = (light(one), light(other));
    // `as` keeps within the limits of a u32. Rounded down, so that nothing passes that shouldn't.
    ((one.max(other) + 0.05) / (one.min(other) + 0.05) * 100.0) as u32
}

fn light(color: Color) -> f64 {
    let part = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            libm::pow((value + 0.055) / 1.055, 2.4)
        }
    };
    0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
}

impl Theme {
    /// How well these two can be told apart, from 100 to 2100.
    pub fn contrast(&self, one: crate::Tone, other: crate::Tone) -> u32 {
        contrast(self.color(one), self.color(other))
    }
}
