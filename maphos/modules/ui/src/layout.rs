//! Where every element lies. Everything here is in pixels of the screen.
use crate::area::Area;
use crate::element::{Align, Element, Kind, Size};
use crate::frame::Screen;
use crate::input::Memory;
use crate::rules::FINGER;
use crate::text::{Block, Fonts, LONGEST, Words, line_height};
use crate::theme::Tone;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use sim_api::{Role, Tree};

/// The height of a list's inside. More than this is taken for "no end".
const ENDLESS: i32 = 1 << 24;
/// Corners aren't rounder than this, so that drawing stays in numbers that tiny-skia can handle.
const ROUNDEST: i32 = 2_000;
/// Text isn't larger than this. Far larger letters are too much for what draws them, and each takes its size
/// squared of memory.
const LARGEST_TEXT: i32 = 2_000;

fn endless(length: i32) -> bool {
    length > ENDLESS / 2
}

/// The same in every tree in which the element exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Id(u64);

impl Id {
    const ROOT: Self = Self(0xcbf2_9ce4_8422_2325);

    /// FNV-1a. Two elements with the same number are told apart by [`Layout::name`].
    fn with(self, bytes: &[u8]) -> Self {
        Self(bytes.iter().fold(self.0, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        }))
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Reacts<A> {
    No,
    Button(A),
    Field {
        change: fn(String) -> A,
        submit: Option<A>,
    },
}

/// The text of an element, set and placed.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub block: Arc<Block>,
    /// Where the block starts.
    pub x: i32,
    pub y: i32,
    /// The room for it.
    pub area: Area,
    pub tone: Tone,
    pub size: u32,
    pub weight: u16,
    pub cut: bool,
    /// Whether that is on purpose.
    pub may_cut: bool,
    pub caret: Option<Area>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Scroll {
    pub offset: i32,
    /// The largest offset.
    pub range: i32,
}

/// An element after layout. All of them are in one list, each before those inside it, which is also the order of
/// drawing.
#[derive(Clone, Debug)]
pub(crate) struct Item<A> {
    pub id: Id,
    pub parent: Option<usize>,
    /// The first one that isn't inside it.
    pub end: usize,
    /// Those directly inside it.
    pub children: Vec<usize>,
    /// Whether each of these lies below the one before, as in a list. Then those at some height are found quickly.
    pub downwards: bool,
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub enabled: bool,
    pub focused: bool,
    pub area: Area,
    /// Without what the elements around it cut off.
    pub visible: Option<Area>,
    /// Without its border. Cuts off what is inside it.
    pub inside: Area,
    pub fill: Option<Tone>,
    pub border: Option<(i32, Tone)>,
    pub radius: i32,
    pub padding: [i32; 4],
    pub opacity: u8,
    pub text: Option<Run>,
    pub reacts: Reacts<A>,
    pub scroll: Option<Scroll>,
    /// Whether it is in something that scrolls, so that it may lie outside of it.
    pub in_list: bool,
    /// Whether it got less than it needs.
    pub squeezed: bool,
    /// Whether it has children that are left out, as they are too deep.
    pub too_deep: bool,
}

impl<A> Item<A> {
    pub fn reacts(&self) -> bool {
        !matches!(self.reacts, Reacts::No) && self.opacity > 0
    }

    /// Its label, or else its role.
    pub fn called(&self) -> String {
        if self.label.is_empty() {
            format!("{:?}", self.role).to_lowercase()
        } else {
            self.label.clone()
        }
    }

    /// Whether a finger can't go through it to what is below.
    pub fn stops(&self) -> bool {
        self.opacity > 0 && (self.fill.is_some() || self.reacts())
    }
}

pub(crate) struct Layout<'a, A> {
    pub fonts: &'a mut Fonts,
    pub memory: &'a Memory,
    pub screen: &'a Screen,
    pub items: Vec<Item<A>>,
    pub used: BTreeSet<Id>,
}

/// What an element gets from those around it.
#[derive(Clone, Copy)]
struct Around {
    parent: Option<usize>,
    depth: usize,
    id: Id,
    clip: Option<Area>,
    opacity: u8,
    /// The colour for text.
    on: Tone,
    in_list: bool,
}

/// A child: how long along its parent's direction, and how wide across it.
struct Share {
    along: i32,
    across: i32,
    /// How wide it would like to be.
    natural: i32,
}

pub(crate) fn layout<A: Clone>(
    fonts: &mut Fonts,
    memory: &Memory,
    screen: &Screen,
    root: &Element<A>,
) -> Vec<Item<A>> {
    let mut layout = Layout {
        fonts,
        memory,
        screen,
        items: Vec::new(),
        used: BTreeSet::new(),
    };
    let area = Area::new(0, 0, screen.wide(), screen.high());
    layout.place(
        root,
        area,
        Around {
            parent: None,
            depth: 0,
            id: Id::ROOT,
            clip: Some(area),
            opacity: 255,
            on: Tone::Text,
            in_list: false,
        },
    );
    layout.items
}

impl<A: Clone> Layout<'_, A> {
    fn px(&self, length: u16) -> i32 {
        self.screen.px(length)
    }

    fn size(&self, element: &Element<A>) -> u32 {
        let size = self.px(element.text_size);
        size.clamp(1, LARGEST_TEXT).unsigned_abs()
    }

    /// Border and padding.
    fn inset(&self, element: &Element<A>) -> [i32; 4] {
        let border = element.border.map_or(0, |(width, _)| self.px(width));
        element
            .padding
            .map(|side| self.px(side).saturating_add(border))
    }

    fn words(&self, element: &Element<A>, text: &str, width: Option<i32>, lines: u16) -> Words {
        Words {
            text: text.into(),
            size: self.size(element),
            weight: element.weight,
            width,
            lines,
            align: element.text_align,
        }
    }

    /// How large it wants to be, if it can have this much. Never more than that.
    fn measure(
        &mut self,
        element: &Element<A>,
        width: i32,
        height: i32,
        depth: usize,
    ) -> (i32, i32) {
        if depth >= Tree::MAX_DEPTH {
            return (0, 0);
        }
        let limit = |size: Size, room: i32| match size {
            Size::Fixed(length) => self.px(length).min(room),
            _ => room,
        };
        let (width, height) = (limit(element.width, width), limit(element.height, height));
        let inset = self.inset(element);
        let inner = Area::new(0, 0, width, height).without(inset);
        let (inner_w, inner_h) = (inner.w, inner.h);
        let (w, h) = match &element.kind {
            Kind::Spacer => (0, 0),
            Kind::Text(text) => self.measure_text(element, text, inner_w),
            Kind::Button { label, .. } if element.children.is_empty() => {
                self.measure_text(element, label, inner_w)
            }
            Kind::Field { .. } => (inner_w, line_height(self.size(element))),
            Kind::Stack | Kind::Button { .. } => {
                let (mut w, mut h) = (0, 0);
                for child in &element.children {
                    let (child_w, child_h) = self.measure(child, inner_w, inner_h, depth + 1);
                    w = w.max(filled(child.width, child_w, inner_w));
                    h = h.max(filled(child.height, child_h, inner_h));
                }
                (w, h)
            }
            Kind::Column | Kind::Row | Kind::List => {
                let room = if matches!(element.kind, Kind::List) {
                    ENDLESS
                } else {
                    inner_h
                };
                let shares = self.share(element, inner_w, room, depth);
                let across = shares.iter().map(|share| share.natural).max().unwrap_or(0);
                let along = shares.iter().fold(self.gaps(element), |sum, share| {
                    sum.saturating_add(share.along)
                });
                if matches!(element.kind, Kind::Row) {
                    (along, across)
                } else {
                    (across, along)
                }
            }
        };
        let least = match element.kind {
            Kind::Button { .. } | Kind::Field { .. } => self.px(FINGER),
            _ => 0,
        };
        let whole = |size: Size, inside: i32, one: i32, other: i32, room: i32| match size {
            Size::Fixed(_) => room,
            _ => inside
                .saturating_add(one)
                .saturating_add(other)
                .max(least)
                .min(room),
        };
        let [top, right, bottom, left] = inset;
        (
            whole(element.width, w, left, right, width),
            whole(element.height, h, top, bottom, height),
        )
    }

    fn measure_text(&mut self, element: &Element<A>, text: &str, width: i32) -> (i32, i32) {
        let words = self.words(element, text, Some(width), u16::MAX);
        let block = self.fonts.set(words);
        let lines = i32::from(block.lines.min(element.lines));
        (
            block.width,
            lines.saturating_mul(line_height(self.size(element))),
        )
    }

    fn gaps(&self, element: &Element<A>) -> i32 {
        let count = i32::try_from(element.children.len().saturating_sub(1)).unwrap_or(i32::MAX);
        self.px(element.gap).saturating_mul(count)
    }

    /// Shares the room of a row, column or list among its children.
    fn share(&mut self, element: &Element<A>, width: i32, height: i32, depth: usize) -> Vec<Share> {
        let in_row = matches!(element.kind, Kind::Row);
        let (room, across) = if in_row {
            (width, height)
        } else {
            (height, width)
        };
        let mut left = room.saturating_sub(self.gaps(element)).max(0);
        let mut weights = 0;
        let mut shares = Vec::with_capacity(element.children.len());
        let weight = |child: &Element<A>| {
            let size = if in_row { child.width } else { child.height };
            match (size, &child.kind) {
                _ if endless(room) => None,
                (Size::Fill(weight), _) => Some(i64::from(weight.max(1))),
                (Size::Fit, Kind::Spacer) => Some(1),
                _ => None,
            }
        };
        let measure = |this: &mut Self, child: &Element<A>, room: i32| {
            let (w, h) = if in_row {
                (room, across)
            } else {
                (across, room)
            };
            let (w, h) = this.measure(child, w, h, depth + 1);
            let (along, natural) = if in_row { (w, h) } else { (h, w) };
            let size = if in_row { child.height } else { child.width };
            let natural = filled(size, natural, across);
            let stretch = element.align == Align::Stretch && size == Size::Fit;
            Share {
                along,
                across: if stretch { across } else { natural },
                natural,
            }
        };
        for child in &element.children {
            shares.push(if let Some(weight) = weight(child) {
                weights += weight;
                None
            } else {
                let share = measure(self, child, left);
                left = left.saturating_sub(share.along);
                Some(share)
            });
        }
        let children = element.children.iter().zip(shares);
        children
            .map(|(child, share)| {
                share.unwrap_or_else(|| {
                    let weight = weight(child).unwrap_or(1);
                    let part = i64::from(left) * weight / weights.max(1);
                    let part = i32::try_from(part).unwrap_or(left).clamp(0, left);
                    weights -= weight;
                    left -= part;
                    Share {
                        along: part,
                        ..measure(self, child, part)
                    }
                })
            })
            .collect()
    }

    /// The same as the last time, and different from all others in this tree.
    fn name(&mut self, parent: Id, element: &Element<A>, index: usize) -> Id {
        let (kind, own) = match &element.kind {
            Kind::Column => (b'c', None),
            Kind::Row => (b'r', None),
            Kind::Stack => (b's', None),
            Kind::List => (b'l', None),
            Kind::Spacer => (b'-', None),
            Kind::Text(_) => (b't', None),
            Kind::Button { label, .. } => (b'b', Some(label)),
            Kind::Field { label, .. } => (b'f', Some(label)),
        };
        let id = parent.with(&[0xff, kind]);
        let mut id = match element.key.as_ref().or(own) {
            Some(key) => id.with(&[1]).with(key.as_bytes()),
            None => id.with(&[0]).with(&index.to_le_bytes()),
        };
        while !self.used.insert(id) {
            id = id.with(&[2]);
        }
        id
    }

    fn place(&mut self, element: &Element<A>, area: Area, around: Around) {
        let index = self.items.len();
        let id = around.id;
        let (label, reacts) = match &element.kind {
            Kind::Text(text) => (text.as_str(), Reacts::No),
            Kind::Button { label, action } => (label.as_str(), Reacts::Button(action.clone())),
            Kind::Field {
                label,
                change,
                submit,
                ..
            } => {
                let (change, submit) = (*change, submit.clone());
                (label.as_str(), Reacts::Field { change, submit })
            }
            _ => ("", Reacts::No),
        };
        let can_react = !matches!(reacts, Reacts::No);
        let enabled = element.enabled || !can_react;
        let focused = can_react && enabled && self.memory.focus == Some(id);
        let mut opacity = fade(around.opacity, element.opacity);
        if can_react && enabled && self.memory.pressed() == Some(id) {
            opacity = fade(opacity, 204);
        }
        let fill = match element.fill {
            Some(_) if !enabled => Some(Tone::Disabled),
            fill => fill,
        };
        let on = match fill {
            _ if !enabled => Tone::OnDisabled,
            Some(tone) => tone.on(),
            None => around.on,
        };
        let border = element.border.map(|(width, tone)| (self.px(width), tone));
        let shown_border = if focused {
            Some((self.px(2).max(1), Tone::Focus))
        } else {
            border
        };
        let inner = area.without(self.inset(element));
        let wanted = |size: Size, got: i32| matches!(size, Size::Fixed(n) if self.px(n) > got);
        let shows = can_react || !label.trim().is_empty();
        let squeezed = wanted(element.width, area.w)
            || wanted(element.height, area.h)
            || (shows && (area.w == 0 || area.h == 0));
        let text = self.text(
            element,
            inner,
            if enabled {
                element.color.unwrap_or(on)
            } else {
                on
            },
            focused,
        );
        let edge = border.map_or(0, |(width, _)| width);
        let within = area.without([edge; 4]);
        self.items.push(Item {
            id,
            parent: around.parent,
            end: index + 1,
            children: Vec::new(),
            downwards: true,
            role: element.role.unwrap_or(match &element.kind {
                _ if around.parent.is_none() => Role::Window,
                Kind::Text(_) => Role::Label,
                Kind::Button { .. } => Role::Button,
                Kind::Field { .. } => Role::TextField,
                Kind::List => Role::List,
                _ => Role::Group,
            }),
            label: element.label.clone().unwrap_or_else(|| label.into()),
            value: match &element.kind {
                Kind::Field { value, .. } => Some(value.clone()),
                _ => element.value.clone(),
            },
            enabled,
            focused,
            area,
            visible: around.clip.and_then(|clip| clip.meet(area)),
            inside: within,
            fill,
            border: shown_border.filter(|(width, _)| *width > 0),
            radius: self
                .px(element.radius)
                .min(area.w / 2)
                .min(area.h / 2)
                .min(ROUNDEST),
            padding: element.padding.map(|side| self.px(side)),
            opacity,
            text,
            reacts,
            scroll: None,
            in_list: around.in_list,
            squeezed,
            too_deep: false,
        });
        if let Some(parent) = around.parent {
            self.belongs(index, area, parent);
        }
        let mut inside = Around {
            parent: Some(index),
            depth: around.depth + 1,
            id,
            clip: around.clip.and_then(|clip| clip.meet(within)),
            opacity,
            on,
            in_list: around.in_list,
        };
        if inside.depth >= Tree::MAX_DEPTH {
            if let Some(item) = self.items.get_mut(index) {
                item.too_deep = !element.children.is_empty();
            }
            return;
        }
        let places = self.places(element, inner, around.depth, index, &mut inside);
        for (number, (child, place)) in element.children.iter().zip(places).enumerate() {
            inside.id = self.name(id, child, number);
            self.place(child, place, inside);
        }
        let end = self.items.len();
        if let Some(item) = self.items.get_mut(index) {
            item.end = end;
        }
    }

    /// Notes a new child of `parent`.
    fn belongs(&mut self, index: usize, area: Area, parent: usize) {
        let last = self.items.get(parent).and_then(|item| item.children.last());
        let last = last.and_then(|last| self.items.get(*last));
        let below = last.is_none_or(|last| last.area.bottom() <= area.y);
        if let Some(parent) = self.items.get_mut(parent) {
            parent.children.push(index);
            parent.downwards &= below;
        }
    }

    /// Where the children go.
    fn places(
        &mut self,
        element: &Element<A>,
        inner: Area,
        depth: usize,
        index: usize,
        inside: &mut Around,
    ) -> Vec<Area> {
        let aligned = |from: i32, room: i32, size: i32| {
            let rest = room.saturating_sub(size).max(0);
            from.saturating_add(match element.align {
                Align::Stretch | Align::Start => 0,
                Align::Center => rest / 2,
                Align::End => rest,
            })
        };
        let in_row = match element.kind {
            Kind::Column | Kind::List => false,
            Kind::Row => true,
            _ => {
                let stretch = element.align == Align::Stretch;
                let one = |size: Size, natural: i32, room: i32| {
                    if stretch && size == Size::Fit {
                        room
                    } else {
                        filled(size, natural, room)
                    }
                };
                let mut places = Vec::with_capacity(element.children.len());
                for child in &element.children {
                    let (w, h) = self.measure(child, inner.w, inner.h, depth + 1);
                    let (w, h) = (one(child.width, w, inner.w), one(child.height, h, inner.h));
                    let (x, y) = (aligned(inner.x, inner.w, w), aligned(inner.y, inner.h, h));
                    places.push(Area::new(x, y, w, h));
                }
                return places;
            }
        };
        let scrolls = matches!(element.kind, Kind::List);
        let room = if scrolls { ENDLESS } else { inner.h };
        let shares = self.share(element, inner.w, room, depth);
        let mut offset = 0;
        if scrolls {
            let length = shares.iter().fold(self.gaps(element), |sum, share| {
                sum.saturating_add(share.along)
            });
            let range = length.saturating_sub(inner.h).max(0);
            offset = self.memory.scrolled(inside.id).clamp(0, range);
            if let Some(item) = self.items.get_mut(index) {
                item.scroll = Some(Scroll { offset, range });
            }
            inside.in_list = true;
        }
        let gap = self.px(element.gap);
        let (start, end) = if in_row {
            (inner.x, inner.right())
        } else {
            (inner.y, inner.bottom())
        };
        let mut at = start.saturating_sub(offset);
        shares
            .into_iter()
            .map(|share| {
                // Gaps alone can be longer than the room.
                let from = if scrolls { at } else { at.min(end) };
                at = at.saturating_add(share.along).saturating_add(gap);
                if in_row {
                    let y = aligned(inner.y, inner.h, share.across);
                    Area::new(from, y, share.along, share.across)
                } else {
                    let x = aligned(inner.x, inner.w, share.across);
                    Area::new(x, from, share.across, share.along)
                }
            })
            .collect()
    }

    fn text(
        &mut self,
        element: &Element<A>,
        inner: Area,
        tone: Tone,
        focused: bool,
    ) -> Option<Run> {
        let size = self.size(element);
        let line = line_height(size);
        let run = |block: Arc<Block>, x, y, tone, cut, may_cut, caret| Run {
            block,
            x,
            y,
            area: inner,
            tone,
            size,
            weight: element.weight,
            cut,
            may_cut,
            caret,
        };
        let middle = |height: i32| inner.y.saturating_add(inner.h.saturating_sub(height) / 2);
        let text = match &element.kind {
            Kind::Text(text) => text,
            Kind::Button { label, .. } if element.children.is_empty() => label,
            Kind::Field { label, value, .. } => {
                let (shown, tone) = if value.is_empty() && !focused {
                    (label, if element.enabled { Tone::Muted } else { tone })
                } else {
                    (value, tone)
                };
                let words = self.words(element, shown, None, 1);
                let block = self.fonts.set(words);
                let thick = self.px(2).max(1);
                let over = block
                    .width
                    .saturating_add(thick)
                    .saturating_sub(inner.w)
                    .max(0);
                let y = middle(line);
                // What is typed last can be seen. A label that is too long shows its start.
                let x = if value.is_empty() {
                    inner.x
                } else {
                    inner.x.saturating_sub(over)
                };
                let after = Area::new(x.saturating_add(block.width), y, thick, line);
                let caret = if focused { after.meet(inner) } else { None };
                let cut = over > 0 || inner.h < line;
                // A value may be longer than its field, as one can go on typing. A label may not.
                return Some(run(
                    block,
                    x,
                    y,
                    tone,
                    cut,
                    !value.is_empty() && inner.h >= line,
                    caret,
                ));
            }
            _ => return None,
        };
        if text.trim().is_empty() {
            return None;
        }
        let words = self.words(element, text, Some(inner.w), u16::MAX);
        let whole = self.fonts.set(words.clone());
        let fit = u16::try_from(inner.h / line)
            .unwrap_or(u16::MAX)
            .max(1)
            .min(element.lines);
        let too_long = text.chars().nth(LONGEST).is_some();
        let cut = whole.lines > fit || whole.width > inner.w || inner.h < line || too_long;
        let block = if whole.lines > fit {
            self.fonts.set(Words {
                lines: fit,
                ..words
            })
        } else {
            whole
        };
        let y = if matches!(element.kind, Kind::Button { .. }) {
            middle(block.height)
        } else {
            inner.y
        };
        // Only lines may be left out on purpose, not parts of them.
        let may_cut = element.may_cut && inner.h >= line && fit == element.lines;
        Some(run(block, inner.x, y, tone, cut, may_cut, None))
    }
}

/// A size that fills takes the room, if there is an end to it.
fn filled(size: Size, natural: i32, room: i32) -> i32 {
    if matches!(size, Size::Fill(_)) && !endless(room) {
        room
    } else {
        natural
    }
}

fn fade(one: u8, other: u8) -> u8 {
    u8::try_from((u16::from(one) * u16::from(other) + 127) / 255).unwrap_or(255)
}
