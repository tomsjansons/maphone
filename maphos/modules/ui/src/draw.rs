//! A list of things to draw, and the pixels they give.
use crate::area::Area;
use crate::frame::Frame;
use crate::layout::Item;
use crate::text::{Block, Fonts};
use crate::theme::Tone;
use alloc::sync::Arc;
use alloc::vec::Vec;
use sim_api::{Color, Rect};
use tiny_skia::{
    FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Shader,
    Transform,
};

/// How wide the bar of a list is.
const BAR: u16 = 3;
/// It isn't shorter than this, however long the list is.
const SHORTEST_BAR: u16 = 24;

/// Something to draw. Nothing outside `clip` is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Draw {
    /// A filled rectangle.
    Fill {
        rect: Rect,
        clip: Rect,
        radius: u32,
        color: Color,
    },
    /// A line along the inside of a rectangle's edge.
    Border {
        rect: Rect,
        clip: Rect,
        radius: u32,
        width: u32,
        color: Color,
    },
    /// Text that is set, from its top left.
    Text {
        block: Arc<Block>,
        x: i32,
        y: i32,
        clip: Rect,
        color: Color,
    },
}

/// Pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Red, green, blue and 255 for each pixel, from the top left, row by row.
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Each pixel as `0x00RRGGBB`, as softbuffer wants them.
    pub fn rgb(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        let (pixels, _) = self.rgba.as_chunks();
        pixels
            .iter()
            .map(|[r, g, b, _]| u32::from_be_bytes([0, *r, *g, *b]))
    }

    /// The colour of one pixel. `None` outside.
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (u64::from(y) * u64::from(self.width) + u64::from(x)) * 4;
        let at = usize::try_from(at).ok()?;
        match self.rgba.get(at..)? {
            [r, g, b, ..] => Some(Color::rgb(*r, *g, *b)),
            _ => None,
        }
    }
}

/// A colour of which only this much can be seen.
pub(crate) fn faded(color: Color, opacity: u8) -> Color {
    let a = mix(color.a, 0, opacity);
    Color { a, ..color }
}

/// `top` on `below`, which hides what is behind.
pub(crate) fn blend(below: Color, top: Color) -> Color {
    Color::rgb(
        mix(top.r, below.r, top.a),
        mix(top.g, below.g, top.a),
        mix(top.b, below.b, top.a),
    )
}

fn mix(top: u8, below: u8, part: u8) -> u8 {
    let part = u32::from(part);
    let sum = u32::from(top) * part + u32::from(below) * (255 - part);
    u8::try_from((sum + 127) / 255).unwrap_or(255)
}

impl<A> Frame<A> {
    /// What to draw, from back to front.
    pub fn draws(&self) -> Vec<Draw> {
        let mut draws = Vec::new();
        // Lists whose end hasn't come yet. Each has its bar on top of what is inside it, and below what follows.
        let mut lists: Vec<&Item<A>> = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            while let Some(list) = lists.pop_if(|list| list.end <= index) {
                draws.extend(self.bar(list));
            }
            if item.scroll.is_some() {
                lists.push(item);
            }
            if !Self::is_drawn(item) {
                continue;
            }
            let Some(visible) = item.visible else {
                continue;
            };
            let (rect, clip, radius) =
                (item.area.into(), visible.into(), item.radius.unsigned_abs());
            let color = |tone| faded(self.screen.theme.color(tone), item.opacity);
            if let Some(tone) = item.fill {
                let color = color(tone);
                draws.push(Draw::Fill {
                    rect,
                    clip,
                    radius,
                    color,
                });
            }
            if let Some((width, tone)) = item.border {
                let (width, color) = (width.unsigned_abs(), color(tone));
                draws.push(Draw::Border {
                    rect,
                    clip,
                    radius,
                    width,
                    color,
                });
            }
            let Some(text) = &item.text else {
                continue;
            };
            // Letters such as "j" can stand out a little from their place. Only text that is too long ends there.
            let room = if text.cut { text.area } else { visible };
            if let Some(clip) = visible.meet(room) {
                let (clip, color) = (clip.into(), color(text.tone));
                let (block, x, y) = (text.block.clone(), text.x, text.y);
                draws.push(Draw::Text {
                    block,
                    x,
                    y,
                    clip,
                    color,
                });
            }
            if let Some(caret) = text.caret.and_then(|caret| caret.meet(visible)) {
                let (rect, color) = (caret.into(), color(text.tone));
                draws.push(Draw::Fill {
                    rect,
                    clip: rect,
                    radius: 0,
                    color,
                });
            }
        }
        draws.extend(lists.iter().rev().filter_map(|list| self.bar(list)));
        draws
    }

    /// The bar at the right of a list that has more than can be seen. It says where one is. It is only drawn, and no
    /// element: taps go through, and it isn't in the described tree.
    fn bar(&self, list: &Item<A>) -> Option<Draw> {
        let area = self.bar_area(list)?;
        let clip = area.meet(list.visible?)?;
        let color = faded(self.screen.theme.color(Tone::Line), list.opacity);
        (list.opacity > 0).then(|| Draw::Fill {
            rect: area.into(),
            clip: clip.into(),
            radius: 0,
            color,
        })
    }

    pub(crate) fn bar_area(&self, list: &Item<A>) -> Option<Area> {
        let scroll = list.scroll.filter(|scroll| scroll.range > 0)?;
        let (inside, wide) = (list.inside, self.screen.px(BAR).max(1).min(list.inside.w));
        let part = |of: i32, by: i32, all: i64| {
            let part = i64::from(of) * i64::from(by) / all.max(1);
            i32::try_from(part).unwrap_or(0)
        };
        let all = i64::from(inside.h) + i64::from(scroll.range);
        let least = self.screen.px(SHORTEST_BAR).min(inside.h);
        let high = part(inside.h, inside.h, all).max(least);
        let down = part(inside.h - high, scroll.offset, scroll.range.into());
        let (x, y) = (inside.right() - wide, inside.y.saturating_add(down));
        Some(Area::new(x, y, wide, high))
    }
}

pub(crate) fn draw(fonts: &mut Fonts, width: u32, height: u32, draws: &[Draw]) -> Picture {
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        let rgba = Vec::new();
        return Picture {
            width: 0,
            height: 0,
            rgba,
        };
    };
    // Black, and nothing shines through. So all pixels stay that way.
    pixmap.fill(tiny_skia::Color::BLACK);
    let whole = Area::from(Rect {
        x: 0,
        y: 0,
        width,
        height,
    });
    for draw in draws {
        match draw {
            Draw::Fill {
                rect,
                clip,
                radius,
                color,
            } => {
                let (area, clip) = (Area::from(*rect), Area::from(*clip).meet(whole));
                let Some(part) = clip.and_then(|clip| clip.meet(area)) else {
                    continue;
                };
                if *radius == 0 {
                    fill(&mut pixmap, part, *color);
                } else {
                    shape(&mut pixmap, area, part, *radius, None, *color);
                }
            }
            Draw::Border {
                rect,
                clip,
                radius,
                width,
                color,
            } => {
                let (area, clip) = (Area::from(*rect), Area::from(*clip).meet(whole));
                let Some(part) = clip.and_then(|clip| clip.meet(area)) else {
                    continue;
                };
                let width = i32::try_from(*width).unwrap_or(i32::MAX);
                if *radius == 0 {
                    sides(&mut pixmap, area, part, width, *color);
                } else {
                    shape(&mut pixmap, area, part, *radius, Some(width), *color);
                }
            }
            Draw::Text {
                block,
                x,
                y,
                clip,
                color,
            } => {
                if let Some(clip) = Area::from(*clip).meet(whole) {
                    write(fonts, &mut pixmap, block, (*x, *y), clip, *color);
                }
            }
        }
    }
    Picture {
        width,
        height,
        rgba: pixmap.take(),
    }
}

/// The pixels of one row. Empty if it isn't in the picture.
fn pixels(pixmap: &mut Pixmap, y: i32, from: i32, to: i32) -> &mut [PremultipliedColorU8] {
    let width = usize::try_from(pixmap.width()).unwrap_or(0);
    let at = |n: i32| usize::try_from(n).unwrap_or(0);
    let start = at(y).saturating_mul(width);
    pixmap
        .pixels_mut()
        .get_mut(start.saturating_add(at(from))..start.saturating_add(at(to).min(width)))
        .unwrap_or_default()
}

fn put(pixel: &mut PremultipliedColorU8, color: Color) {
    let below = Color::rgb(pixel.red(), pixel.green(), pixel.blue());
    let Color { r, g, b, .. } = blend(below, color);
    if let Some(new) = PremultipliedColorU8::from_rgba(r, g, b, 255) {
        *pixel = new;
    }
}

/// Straight edges on whole pixels. Much faster than a path.
fn fill(pixmap: &mut Pixmap, area: Area, color: Color) {
    let solid = PremultipliedColorU8::from_rgba(color.r, color.g, color.b, 255);
    for y in area.y..area.bottom() {
        let row = pixels(pixmap, y, area.x, area.right());
        match solid {
            Some(solid) if color.a == 255 => row.fill(solid),
            _ => row.iter_mut().for_each(|pixel| put(pixel, color)),
        }
    }
}

/// A border without round corners.
fn sides(pixmap: &mut Pixmap, area: Area, clip: Area, width: i32, color: Color) {
    let inner = area.without([width; 4]);
    if inner.w == 0 || inner.h == 0 {
        return fill(pixmap, clip, color);
    }
    let (right, bottom) = (inner.right(), inner.bottom());
    for side in [
        Area::new(area.x, area.y, area.w, width),
        Area::new(area.x, bottom, area.w, width),
        Area::new(area.x, inner.y, width, inner.h),
        Area::new(right, inner.y, width, inner.h),
    ] {
        if let Some(side) = side.meet(clip) {
            fill(pixmap, side, color);
        }
    }
}

/// Round corners. With a `border`, only that.
fn shape(
    pixmap: &mut Pixmap,
    area: Area,
    clip: Area,
    radius: u32,
    border: Option<i32>,
    color: Color,
) {
    // Far outside of the clip it makes no difference where an edge is. So numbers stay small.
    let radius = i32::try_from(radius)
        .unwrap_or(i32::MAX)
        .min(area.w / 2)
        .min(area.h / 2);
    let far = radius.saturating_add(border.unwrap_or(0)).saturating_add(2);
    let near = Area::new(
        clip.x.saturating_sub(far),
        clip.y.saturating_sub(far),
        clip.w.saturating_add(far.saturating_mul(2)),
        clip.h.saturating_add(far.saturating_mul(2)),
    );
    let Some(near) = area.meet(near) else {
        return;
    };
    // If a part is cut off, it is drawn on its own first, and then only the rest is copied.
    let (x, y) = if clip == area {
        (0, 0)
    } else {
        (clip.x, clip.y)
    };
    let at = Area::new(near.x - x, near.y - y, near.w, near.h);
    let mut path = PathBuilder::new();
    rounded(&mut path, at, radius);
    if let Some(width) = border {
        rounded(
            &mut path,
            at.without([width; 4]),
            radius.saturating_sub(width),
        );
    }
    let Some(path) = path.finish() else {
        return;
    };
    let paint = Paint {
        shader: Shader::SolidColor(tiny_skia::Color::from_rgba8(
            color.r, color.g, color.b, color.a,
        )),
        ..Paint::default()
    };
    if clip == area {
        fill_path(pixmap, &path, &paint);
    } else if let Some(mut part) = Pixmap::new(clip.w.unsigned_abs(), clip.h.unsigned_abs()) {
        fill_path(&mut part, &path, &paint);
        let (paint, same) = (PixmapPaint::default(), Transform::identity());
        pixmap.draw_pixmap(clip.x, clip.y, part.as_ref(), &paint, same, None::<&Mask>);
    }
}

/// What is in an inner path is left out.
fn fill_path(pixmap: &mut Pixmap, path: &Path, paint: &Paint<'_>) {
    pixmap.fill_path(path, paint, FillRule::EvenOdd, Transform::identity(), None);
}

fn rounded(path: &mut PathBuilder, area: Area, radius: i32) {
    if area.w == 0 || area.h == 0 {
        return;
    }
    let radius = radius.max(0) as f32;
    let (left, top) = (area.x as f32, area.y as f32);
    let (right, bottom) = (area.right() as f32, area.bottom() as f32);
    // How far a curve's handles are from the corner, to look like a part of a circle.
    let handle = radius * (1.0 - 0.552_284_8);
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(
        right - handle,
        top,
        right,
        top + handle,
        right,
        top + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - handle,
        right - handle,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(left + radius, bottom);
    path.cubic_to(
        left + handle,
        bottom,
        left,
        bottom - handle,
        left,
        bottom - radius,
    );
    path.line_to(left, top + radius);
    path.cubic_to(left, top + handle, left + handle, top, left + radius, top);
    path.close();
}

fn write(
    fonts: &mut Fonts,
    pixmap: &mut Pixmap,
    block: &Block,
    (x, y): (i32, i32),
    clip: Area,
    color: Color,
) {
    let far = block.height / i32::from(block.lines.max(1)) * 2;
    for (glyph, right, down) in &block.glyphs {
        let (x, y) = (x.saturating_add(*right), y.saturating_add(*down));
        // Long text in a list is mostly outside. No letter is higher or lower than two lines.
        if y < clip.y.saturating_sub(far) || y > clip.bottom().saturating_add(far) {
            continue;
        }
        fonts.pixels(*glyph, |right, down, cover| {
            let (x, y) = (x.saturating_add(right), y.saturating_add(down));
            if clip.has(x, y)
                && let [pixel] = pixels(pixmap, y, x, x.saturating_add(1))
            {
                put(pixel, faded(color, cover));
            }
        });
    }
}
