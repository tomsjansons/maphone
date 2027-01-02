//! What is on the screen, in the words of sim-api.
use crate::area::Area;
use crate::draw::{blend, faded};
use crate::frame::{Frame, number};
use crate::layout::Item;
use crate::reach::View;
use crate::text::FONT;
use crate::theme::Tone;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{Border, Color, Node, Paint, Style, Tree};

impl<A> Frame<A> {
    /// Everything on the screen, and if asked for, how it looks.
    pub fn tree(&self, style: bool) -> Tree {
        // From the last one to the first, so that children are ready before their parent.
        let mut ready: Vec<(usize, Node)> = Vec::new();
        let gets_keys = self.ready();
        for (index, item) in self.items.iter().enumerate().rev() {
            let mut children = Vec::new();
            while let Some((_, child)) = ready.pop_if(|(parent, _)| *parent == index) {
                children.push(child);
            }
            let node = Node {
                id: number(index),
                role: item.role,
                label: item.label.clone(),
                value: item.value.clone(),
                enabled: item.enabled,
                focused: gets_keys == Some(index),
                rect: item.area.into(),
                style: style.then(|| self.style(index, item)),
                children,
            };
            ready.push((item.parent.unwrap_or(usize::MAX), node));
        }
        let (_, root) = ready.pop().unwrap_or_else(|| (0, nothing()));
        Tree {
            width: self.screen.wide().unsigned_abs(),
            height: self.screen.high().unsigned_abs(),
            scale: self.screen.percent(),
            on: self.screen.on,
            theme: if style { self.theme() } else { BTreeMap::new() },
            root,
        }
    }

    fn theme(&self) -> BTreeMap<String, Color> {
        let named = |tone: Tone| (tone.name().into(), self.screen.theme.color(tone));
        Tone::ALL.into_iter().map(named).collect()
    }

    fn paint(&self, tone: Tone) -> Paint {
        Paint {
            color: self.screen.theme.color(tone),
            theme: Some(tone.name().into()),
        }
    }

    fn style(&self, index: usize, item: &Item<A>) -> Style {
        let text = item.text.as_ref();
        let now = View::default();
        let seen = self.text_area(index, &now);
        Style {
            color: text.map(|text| self.paint(text.tone)),
            background: item.fill.map(|tone| self.paint(tone)),
            behind: seen.map(|area| {
                let (x, y) = area.middle();
                self.behind(index, x, y, &now)
            }),
            font: text.map(|_| FONT.into()),
            font_size: text.map(|text| text.size),
            font_weight: text.map(|text| text.weight),
            border: item.border.map(|(width, tone)| Border {
                width: width.unsigned_abs(),
                paint: self.paint(tone),
            }),
            radius: item.radius.unsigned_abs(),
            padding: item.padding.map(i32::unsigned_abs),
            opacity: item.opacity,
            visible: item.visible.map(Into::into),
            text_cut_off: text.is_some_and(|text| text.cut),
            covered_by: self.on_top(item).map(number).collect(),
        }
    }

    /// The part of its text that isn't cut off by the elements around it.
    pub(crate) fn text_area(&self, index: usize, view: &View) -> Option<Area> {
        let text = self.items.get(index)?.text.as_ref()?;
        let block = Area::new(text.area.x, text.y, text.area.w, text.block.height);
        let block = block.meet(text.area)?.lower(self.lower(index, view));
        self.seen(index, view)?.meet(block)
    }

    /// What is drawn on top of it, apart from what is inside it.
    pub(crate) fn on_top<'a>(&'a self, item: &'a Item<A>) -> impl Iterator<Item = usize> + 'a {
        let later = self.items.iter().enumerate().skip(item.end);
        later
            .filter(|(_, other)| {
                let both = item.visible.zip(other.visible);
                Self::is_drawn(other) && both.is_some_and(|(one, other)| one.meet(other).is_some())
            })
            .map(|(index, _)| index)
    }

    /// Whether this pixel of it has something filled or a border on top, that isn't inside it.
    pub(crate) fn hidden(&self, item: &Item<A>, x: i32, y: i32, view: &View) -> bool {
        let mut later = self.items.iter().enumerate().skip(item.end);
        later.any(|(index, other)| {
            other.opacity > 0
                && self.has(index, x, y, view)
                && (other.fill.is_some()
                    || other.border.is_some_and(|(width, _)| {
                        let area = other.area.lower(self.lower(index, view));
                        !in_shape(area.without([width; 4]), other.radius - width, x, y)
                    }))
        })
    }

    /// Whether this pixel belongs to the element, which can have round corners.
    fn has(&self, index: usize, x: i32, y: i32, view: &View) -> bool {
        self.seen(index, view).is_some_and(|seen| seen.has(x, y))
            && self.items.get(index).is_some_and(|item| {
                let area = item.area.lower(self.lower(index, view));
                in_shape(area, item.radius, x, y)
            })
    }

    /// The colour of this pixel, before the text of this element and all that comes later is drawn.
    pub(crate) fn behind(&self, index: usize, x: i32, y: i32, view: &View) -> Color {
        let mut below = Color::rgb(0, 0, 0);
        for (number, item) in self.items.iter().enumerate().take(index + 1) {
            if !self.has(number, x, y, view) {
                continue;
            }
            if let Some(tone) = item.fill {
                below = blend(below, faded(self.screen.theme.color(tone), item.opacity));
            }
            if let Some((width, tone)) = item.border
                && !in_shape(
                    item.area
                        .lower(self.lower(number, view))
                        .without([width; 4]),
                    item.radius - width,
                    x,
                    y,
                )
            {
                below = blend(below, faded(self.screen.theme.color(tone), item.opacity));
            }
        }
        below
    }
}

/// Whether the middle of this pixel is in a rectangle with round corners.
fn in_shape(area: Area, radius: i32, x: i32, y: i32) -> bool {
    if !area.has(x, y) {
        return false;
    }
    // Twice the distance from the middle of the corner's circle. Negative along the straight sides.
    let away = |at: i32, from: i32, to: i32| {
        let (at, from, to, radius) = (
            i64::from(at),
            i64::from(from),
            i64::from(to),
            i64::from(radius.max(0)),
        );
        (2 * (from + radius) - (2 * at + 1))
            .max((2 * at + 1) - 2 * (to - radius))
            .max(0)
    };
    let (across, down) = (
        away(x, area.x, area.right()),
        away(y, area.y, area.bottom()),
    );
    across * across + down * down <= 4 * i64::from(radius.max(0)).pow(2)
}

/// There is always a root, so this is never seen.
fn nothing() -> Node {
    Node {
        id: number(0),
        role: sim_api::Role::Window,
        label: "".into(),
        value: None,
        enabled: true,
        focused: false,
        rect: Area::default().into(),
        style: None,
        children: Vec::new(),
    }
}
