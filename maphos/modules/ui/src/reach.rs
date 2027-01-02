//! What a finger can get at: now, or after scrolling. Keys, taps by label and the rules ask here.
use crate::area::Area;
use crate::frame::Frame;
use crate::layout::Item;
use alloc::vec::Vec;

/// A frame with some of its lists scrolled further than they are. Without any, it is the frame as it is.
#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    /// The number of a list, and how far what is in it lies lower than it does now.
    moved: Vec<(usize, i32)>,
}

impl View {
    fn by(&self, list: usize) -> i32 {
        let mut moved = self.moved.iter();
        moved.find(|(one, _)| *one == list).map_or(0, |(_, by)| *by)
    }

    fn with(&self, list: usize, by: i32) -> Self {
        let mut view = self.clone();
        view.moved.retain(|(one, _)| *one != list);
        if by != 0 {
            view.moved.push((list, by));
        }
        view
    }
}

impl<A> Frame<A> {
    /// The lists to scroll for a view, each with its new offset.
    pub(crate) fn offsets(&self, view: &View) -> Vec<(usize, i32)> {
        let offset = |(list, by): &(usize, i32)| {
            let scroll = self.items.get(*list)?.scroll?;
            Some((*list, scroll.offset.saturating_sub(*by)))
        };
        view.moved.iter().filter_map(offset).collect()
    }

    /// How much lower an element lies in this view.
    pub(crate) fn lower(&self, index: usize, view: &View) -> i32 {
        if view.moved.is_empty() {
            return 0;
        }
        let around = self.around(index).skip(1);
        around.fold(0, |sum, list| sum.saturating_add(view.by(list)))
    }

    /// The part of it that isn't cut off in this view. With `list`, which is around it, only what is inside of
    /// that list cuts anything off.
    fn part(&self, index: usize, view: &View, list: Option<usize>) -> Option<Area> {
        let item = self.items.get(index)?;
        let mut part = Some(item.area.lower(self.lower(index, view)));
        for around in self.around(index).skip(1) {
            if Some(around) == list {
                return part;
            }
            let inside = self.items.get(around)?.inside;
            part = part?.meet(inside.lower(self.lower(around, view)));
        }
        part?.meet(self.items.first()?.area)
    }

    /// The part of it that isn't cut off in this view.
    pub(crate) fn seen(&self, index: usize, view: &View) -> Option<Area> {
        if view.moved.is_empty() {
            self.items.get(index)?.visible
        } else {
            self.part(index, view, None)
        }
    }

    /// Whether something later in the list takes the tap from `index`.
    fn takes_tap(&self, index: usize, later: usize) -> bool {
        match self.items.get(index) {
            // Something inside it can want the tap for itself.
            Some(item) if item.reacts() => self.reacting(later) != Some(index),
            Some(item) => later >= item.end,
            None => false,
        }
    }

    /// The parts of `start` where a tap would get to this element, if of the later ones only `others` were there.
    fn free(
        &self,
        index: usize,
        start: Option<Area>,
        others: core::ops::Range<usize>,
        seen: impl Fn(usize) -> Option<Area>,
    ) -> Vec<Area> {
        let mut free = Vec::new();
        // Where nothing was found yet, from the top down.
        let mut open: Vec<Area> = start.into_iter().collect();
        for other in others.rev() {
            if open.is_empty() {
                break;
            }
            if !self.items.get(other).is_some_and(Item::stops) {
                continue;
            }
            let Some(area) = seen(other) else {
                continue;
            };
            if !self.takes_tap(index, other) {
                free.extend(open.iter().filter_map(|part| part.meet(area)));
            }
            open = open.iter().flat_map(|part| part.around(area)).collect();
        }
        free.append(&mut open);
        free
    }

    /// Where to tap it in this view: in the middle, or else in the middle of the largest part that is free.
    pub(crate) fn spot(&self, index: usize, view: &View) -> Option<(i32, i32)> {
        let seen = self.seen(index, view)?;
        if self.over_middle(index, view).is_none() {
            return Some(seen.middle());
        }
        let others = index + 1..self.items.len();
        let free = self.free(index, Some(seen), others, |other| self.seen(other, view));
        let largest = free.into_iter().max_by_key(|part| part.size())?;
        Some(largest.middle())
    }

    /// What takes the tap in its middle.
    pub(crate) fn over_middle(&self, index: usize, view: &View) -> Option<usize> {
        let (x, y) = self.seen(index, view)?.middle();
        let later = self.items.iter().enumerate().skip(index + 1).rev();
        later
            .filter(|(_, item)| item.stops())
            .map(|(other, _)| other)
            .find(|other| self.seen(*other, view).is_some_and(|area| area.has(x, y)))
            .filter(|other| self.takes_tap(index, *other))
    }

    /// The view in which it can be tapped best. If it can't be in any, the one that shows most of it.
    pub(crate) fn look(&self, index: usize) -> View {
        let is_list = |index: &usize| {
            let item = self.items.get(*index);
            item.is_some_and(|item| item.scroll.is_some())
        };
        let lists: Vec<usize> = self.around(index).skip(1).filter(is_list).collect();
        // As little as needed to see all of it, in the innermost list first.
        let mut shown = View::default();
        for list in &lists {
            let (Some(item), Some(around)) = (self.items.get(index), self.items.get(*list)) else {
                break;
            };
            let item = item.area.lower(self.lower(index, &shown));
            let inside = around.inside.lower(self.lower(*list, &shown));
            let below = item.bottom().saturating_sub(inside.bottom()).max(0);
            // If it is higher than the list, its top counts.
            let up = below.min(item.y.saturating_sub(inside.y));
            shown = shown.with(*list, self.at_most(*list, up.saturating_neg()));
        }
        if self.over_middle(index, &shown).is_none() {
            return shown;
        }
        // Something floats over that place.
        let mut views = lists.iter();
        let view = views.find_map(|list| self.beside(index, *list, &shown));
        view.unwrap_or(shown)
    }

    /// What is in this list can't be moved further than it scrolls.
    fn at_most(&self, list: usize, lower: i32) -> i32 {
        let scroll = self.items.get(list).and_then(|item| item.scroll);
        scroll.map_or(0, |scroll| {
            lower.clamp(scroll.offset.saturating_sub(scroll.range), scroll.offset)
        })
    }

    /// Scrolls one list so that as much as possible of the element lies where nothing is on top.
    fn beside(&self, index: usize, list: usize, view: &View) -> Option<View> {
        let end = self.items.get(list)?.end;
        // What is in the list moves together with the element, and everything else stays.
        let moving = |other| self.part(other, view, Some(list));
        let own = self.free(index, moving(index), index + 1..end, moving);
        let inside = self.items.get(list)?.inside;
        let inside = inside.lower(self.lower(list, view));
        let room = self.seen(list, view).and_then(|seen| seen.meet(inside));
        let others = end..self.items.len();
        let room = self.free(index, room, others, |other| self.seen(other, view));
        let mut best = (0, 0);
        for part in &own {
            for place in &room {
                let middle = place.h.saturating_sub(part.h) / 2;
                let lower = place.y.saturating_add(middle).saturating_sub(part.y);
                let lower = self.at_most(list, view.by(list).saturating_add(lower));
                let there = part.lower(lower.saturating_sub(view.by(list)));
                let size = there.meet(*place).map_or(0, Area::size);
                if size > best.0 {
                    best = (size, lower);
                }
            }
        }
        (best.0 > 0).then(|| view.with(list, best.1))
    }

    /// Whether a finger can get at it, maybe after scrolling.
    pub(crate) fn reachable(&self, index: usize) -> bool {
        self.spot(index, &self.look(index)).is_some()
    }

    /// Whether keys get to it. They do if it is scrolled away, but not if it is covered.
    pub(crate) fn takes_keys(&self, index: usize) -> bool {
        let now = View::default();
        if self.seen(index, &now).is_some() {
            self.spot(index, &now).is_some()
        } else {
            self.reachable(index)
        }
    }
}
