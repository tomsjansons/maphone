//! A screen at one moment: the tree that was given, and where everything in it lies.
use crate::area::Area;
use crate::element::Element;
use crate::layout::Item;
use crate::reach::View;
use crate::theme::{Theme, Tone};
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{NodeId, Role, ScreenProblem};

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

    /// The one element with precisely this label, to look at it. Text inside something that can be tapped stands for
    /// that. With a role, only what has it counts, so text inside a button can be meant itself. Of several, those
    /// that a finger can get at count, maybe after scrolling. If that still leaves several, it is a problem.
    pub fn find(&self, label: &str, role: Option<Role>) -> Result<NodeId, ScreenProblem> {
        self.search(label, role).map(number)
    }

    /// The one that [`crate::Ui::tap`] taps for this label. The same as [`Frame::find`] without a role, but what can't
    /// be tapped doesn't count.
    pub fn find_to_tap(&self, label: &str) -> Result<NodeId, ScreenProblem> {
        self.search_to_tap(label, None).map(number)
    }

    /// Whether anything at all can be tapped now, maybe after scrolling.
    pub fn can_be_tapped(&self) -> bool {
        !self.can_be_used().is_empty()
    }

    pub(crate) fn search(&self, label: &str, role: Option<Role>) -> Result<usize, ScreenProblem> {
        let named = self.named(label)?;
        let Some(role) = role else {
            let whole = |index: &usize| self.reacting(*index).unwrap_or(*index);
            return self.only(label, named.iter().map(whole).collect());
        };
        self.only(label, self.with_role(label, named, role)?)
    }

    /// Of these, those with this role, or else what can be tapped around them if that has it. At least one.
    fn with_role(
        &self,
        label: &str,
        named: Vec<usize>,
        role: Role,
    ) -> Result<Vec<usize>, ScreenProblem> {
        let has = |index: &usize| self.items.get(*index).is_some_and(|item| item.role == role);
        let one = |index: &usize| {
            Some(*index)
                .filter(has)
                .or(self.reacting(*index).filter(has))
        };
        let found: Vec<usize> = named.iter().filter_map(one).collect();
        if found.is_empty() {
            let mut there_are: Vec<Role> = Vec::new();
            for index in named {
                there_are.extend(self.items.get(index).map(|item| item.role));
            }
            there_are.sort();
            there_are.dedup();
            return Err(ScreenProblem::NoRole {
                label: label.into(),
                role,
                there_are,
            });
        }
        Ok(found)
    }

    /// With a role, either what reacts has it, or the text inside that has the label.
    pub(crate) fn search_to_tap(
        &self,
        label: &str,
        role: Option<Role>,
    ) -> Result<usize, ScreenProblem> {
        let mut named = self.named(label)?;
        if let Some(role) = role {
            named = self.with_role(label, named, role)?;
        }
        let found: Vec<usize> = named.iter().filter_map(|one| self.reacting(*one)).collect();
        if found.is_empty() {
            return Err(ScreenProblem::NotTappable {
                label: label.into(),
            });
        }
        self.only(label, found)
    }

    /// Everything with this label. At least one.
    fn named(&self, label: &str) -> Result<Vec<usize>, ScreenProblem> {
        let items = self.items.iter().enumerate();
        let named = items.filter(|(_, item)| item.label == label && item.opacity > 0);
        let named: Vec<usize> = named.map(|(index, _)| index).collect();
        if label.is_empty() || named.is_empty() {
            return Err(ScreenProblem::NoLabel {
                label: label.into(),
                there_are: self.labels(),
            });
        }
        Ok(named)
    }

    /// The only one of these, where those that a finger can get at come first.
    fn only(&self, label: &str, mut found: Vec<usize>) -> Result<usize, ScreenProblem> {
        found.sort_unstable();
        found.dedup();
        if let [one] = found[..] {
            return Ok(one);
        }
        let reachable = |index: &usize| self.reachable(*index);
        if found.iter().any(reachable) {
            found.retain(reachable);
        }
        match found[..] {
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
        let items = self.items.iter().enumerate();
        let can =
            items.filter(|(index, item)| item.reacts() && item.enabled && self.reachable(*index));
        can.map(|(index, _)| index).collect()
    }

    /// The topmost element at this pixel that a finger can't go through.
    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let there = self.within(Area::pixel(x, y), &View::default());
        let mut there = there.into_iter().rev().map(|(index, _)| index);
        there.find(|index| self.items.get(*index).is_some_and(Item::stops))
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

    /// Whether something is drawn for it alone.
    pub(crate) fn is_drawn(item: &Item<A>) -> bool {
        let something = item.fill.is_some() || item.border.is_some() || item.text.is_some();
        something && item.opacity > 0
    }

    /// What has the focus. Maybe it is covered, and gets no keys.
    pub(crate) fn focus(&self) -> Option<usize> {
        self.items.iter().position(|item| item.focused)
    }

    /// What keys go to.
    pub(crate) fn ready(&self) -> Option<usize> {
        self.focus().filter(|index| self.takes_keys(*index))
    }

    /// Why no tap or key gets to this one, in this view.
    pub(crate) fn why_not(&self, index: usize, view: &View) -> ScreenProblem {
        let cover = self.over_middle(index, view);
        let cover = cover.and_then(|cover| self.items.get(cover));
        let label = self.items.get(index).map(|item| item.label.clone());
        match (cover, label) {
            (Some(cover), Some(label)) => ScreenProblem::Covered {
                label,
                by: cover.called(),
            },
            _ => ScreenProblem::Outside {
                width: self.screen.wide().unsigned_abs(),
                height: self.screen.high().unsigned_abs(),
            },
        }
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
