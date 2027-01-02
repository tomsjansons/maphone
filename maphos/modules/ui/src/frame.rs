//! A screen at one moment: the tree that was given, and where everything in it lies.
use crate::element::Element;
use crate::layout::{Item, Reacts};
use crate::theme::{Theme, Tone};
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{NodeId, ScreenProblem};

/// What is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    /// In pixels. At least 1 and at most [`Screen::LARGEST`], other values are taken as the nearest of these.
    pub width: u32,
    /// The same.
    pub height: u32,
    /// How many pixels a length of 100 gets. From 25 to 1000. The A30 has 150, a modern phone with 1080x2400 has 300.
    pub scale: u32,
    /// Its colours.
    pub theme: Theme,
    /// Whether it is lit. If not, it is black, whatever it is given.
    pub on: bool,
}

impl Screen {
    /// Pixels in one direction.
    pub const LARGEST: u32 = 8_192;
    /// As on the A30.
    pub const A30: Self = Self {
        width: 540,
        height: 1132,
        scale: 150,
        theme: Theme::LIGHT,
        on: true,
    };
    /// As on a modern phone.
    pub const MODERN: Self = Self {
        width: 1080,
        height: 2400,
        scale: 300,
        ..Self::A30
    };

    /// The same with other colours.
    #[must_use]
    pub fn theme(self, theme: Theme) -> Self {
        Self { theme, ..self }
    }

    pub(crate) fn wide(&self) -> i32 {
        self.width.clamp(1, Self::LARGEST).cast_signed()
    }

    pub(crate) fn high(&self) -> i32 {
        self.height.clamp(1, Self::LARGEST).cast_signed()
    }

    /// The scale that counts.
    pub(crate) fn percent(&self) -> u16 {
        u16::try_from(self.scale).unwrap_or(1000).clamp(25, 1000)
    }

    pub(crate) fn px(&self, length: u16) -> i32 {
        // At most 655 350.
        ((u32::from(length) * u32::from(self.percent()) + 50) / 100).cast_signed()
    }
}

/// A screen after layout. Ask it what is where, or let [`crate::Ui`] draw it or send taps to it.
#[derive(Clone, Debug)]
pub struct Frame<A> {
    pub(crate) screen: Screen,
    pub(crate) root: Element<A>,
    pub(crate) items: Vec<Item<A>>,
}

impl<A> Frame<A> {
    /// What it was laid out for.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// The one element with precisely this label. If several have it, the one that can be tapped counts. Text
    /// inside something that can be tapped stands for that.
    pub fn find(&self, label: &str) -> Result<NodeId, ScreenProblem> {
        self.search(label).map(number)
    }

    pub(crate) fn search(&self, label: &str) -> Result<usize, ScreenProblem> {
        let mut found: Vec<usize> = Vec::new();
        let items = self.items.iter().enumerate();
        for (index, _) in items.filter(|(_, item)| item.label == label && item.opacity > 0) {
            let index = self.reacting(index).unwrap_or(index);
            if !label.is_empty() && !found.contains(&index) {
                found.push(index);
            }
        }
        let can_be_tapped = |index: &usize| self.items.get(*index).is_some_and(Item::reacts);
        if found.iter().any(can_be_tapped) {
            found.retain(can_be_tapped);
        }
        match found[..] {
            [] => Err(ScreenProblem::NoLabel {
                label: label.into(),
                there_are: self.labels(),
            }),
            [one] => Ok(one),
            _ => Err(ScreenProblem::Several {
                label: label.into(),
                at: found
                    .iter()
                    .filter_map(|index| Some(self.items.get(*index)?.area.into()))
                    .collect(),
            }),
        }
    }

    /// The labels that can be tapped.
    fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = Vec::new();
        for index in self.can_be_used() {
            if let Some(item) = self.items.get(index)
                && !item.label.is_empty()
                && !labels.contains(&item.label)
            {
                labels.push(item.label.clone());
            }
        }
        labels
    }

    /// What can be tapped now, maybe after scrolling.
    pub(crate) fn can_be_used(&self) -> Vec<usize> {
        let can = |(index, item): &(usize, &Item<A>)| {
            let reachable =
                item.visible.is_some() || (item.in_list && item.area.w > 0 && item.area.h > 0);
            item.reacts() && item.enabled && reachable && self.covered(*index).is_none()
        };
        let items = self.items.iter().enumerate().filter(can);
        items.map(|(index, _)| index).collect()
    }

    /// The topmost element at this pixel that a finger can't go through.
    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.items.iter().rposition(|item| {
            item.opacity > 0
                && (item.fill.is_some() || item.reacts())
                && item.visible.is_some_and(|visible| visible.has(x, y))
        })
    }

    /// The element itself or the nearest around it that can be tapped.
    pub(crate) fn reacting(&self, index: usize) -> Option<usize> {
        self.around(index)
            .find(|index| self.items.get(*index).is_some_and(Item::reacts))
    }

    /// The element itself, its parent, and so on.
    pub(crate) fn around(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        core::iter::successors(Some(index), |index| self.items.get(*index)?.parent)
    }

    /// What lies on top of it, where a tap on it would go.
    pub(crate) fn covered(&self, index: usize) -> Option<usize> {
        let item = self.items.get(index)?;
        let (x, y) = item.visible?.middle();
        self.hit(x, y).filter(|hit| {
            // Something inside it can want the tap for itself.
            let inner = item.reacts() && self.reacting(*hit) != Some(index);
            *hit >= item.end || (*hit > index && inner)
        })
    }

    /// Whether something is drawn for it alone.
    pub(crate) fn is_drawn(item: &Item<A>) -> bool {
        let something = item.fill.is_some() || item.border.is_some() || item.text.is_some();
        something && item.opacity > 0
    }

    /// The field that is ready to be typed into.
    pub(crate) fn field(&self) -> Option<&Item<A>> {
        self.items
            .iter()
            .find(|item| item.focused && matches!(item.reacts, Reacts::Field { .. }))
    }
}

/// The number of an element in this frame is its place in the list.
pub(crate) fn number(index: usize) -> NodeId {
    NodeId(u32::try_from(index).unwrap_or(u32::MAX))
}

/// The tree as it is shown: on a background, or nothing but black.
pub(crate) fn whole<A>(screen: &Screen, root: Element<A>) -> Element<A> {
    if screen.on {
        crate::stack([root].into()).fill(Tone::Background)
    } else {
        crate::stack([].into()).fill(Tone::Off)
    }
}
