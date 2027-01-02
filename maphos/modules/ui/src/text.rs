//! Text to lines of glyphs. cosmic-text does the work.
use crate::element::TextAlign;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics,
    Shaping, SwashCache, SwashContent, Weight, Wrap, fontdb,
};

/// The only font there is. See `font/`.
pub(crate) const FONT: &str = "Inter";
static FILE: &[u8] = include_bytes!("../font/Inter.ttf");

/// More of one text is never drawn. It is far more than fits on a screen.
pub(crate) const LONGEST: usize = 5_000;
/// How much is remembered before it is thrown away.
const BLOCKS: usize = 1_000;
const GLYPHS: usize = 4_000;
/// The same in bytes, as one large letter can need 4 MB.
const PIXELS: usize = 64 << 20;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Words {
    pub text: String,
    /// In pixels.
    pub size: u32,
    pub weight: u16,
    /// Lines are broken here. `None`: one line, however long.
    pub width: Option<i32>,
    /// More lines are left out, and the last one ends with "…".
    pub lines: u16,
    pub align: TextAlign,
}

/// Text that is set: which glyph goes where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub(crate) glyphs: Vec<(CacheKey, i32, i32)>,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) lines: u16,
}

pub(crate) struct Fonts {
    system: FontSystem,
    swash: SwashCache,
    /// How many bytes the glyphs in `swash` have.
    pixels: usize,
    /// Only to be faster. What comes out is the same without them.
    blocks: BTreeMap<Words, Arc<Block>>,
}

impl fmt::Debug for Fonts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Fonts")
    }
}

/// How high a line is.
pub(crate) fn line_height(size: u32) -> i32 {
    i32::try_from(size.saturating_mul(13) / 10)
        .unwrap_or(i32::MAX)
        .max(1)
}

impl Fonts {
    pub fn new() -> Self {
        let mut fonts = fontdb::Database::new();
        fonts.load_font_source(fontdb::Source::Binary(Arc::new(FILE)));
        Self {
            // Letters that the font doesn't have are drawn as a box, as there is no other font.
            system: FontSystem::new_with_locale_and_db("en-US".into(), fonts),
            swash: SwashCache::new(),
            pixels: 0,
            blocks: BTreeMap::new(),
        }
    }

    pub fn set(&mut self, words: Words) -> Arc<Block> {
        if let Some(block) = self.blocks.get(&words) {
            return block.clone();
        }
        let block = Arc::new(self.set_anew(&words));
        if self.blocks.len() >= BLOCKS {
            self.blocks.clear();
        }
        self.blocks.insert(words, block.clone());
        block
    }

    fn set_anew(&mut self, words: &Words) -> Block {
        let clean: String = words
            .text
            .chars()
            .take(LONGEST)
            .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
            .map(|c| {
                if c == '\n' && words.width.is_none() {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let line = line_height(words.size);
        let metrics = Metrics::new(words.size.max(1) as f32, line as f32);
        let mut buffer = Buffer::new_empty(metrics);
        match words.width {
            Some(width) => {
                buffer.set_size(Some(width.max(1) as f32), None);
                buffer.set_wrap(Wrap::WordOrGlyph);
            }
            None => buffer.set_wrap(Wrap::None),
        }
        if words.lines < u16::MAX {
            let lines = EllipsizeHeightLimit::Lines(usize::from(words.lines.max(1)));
            buffer.set_ellipsize(Ellipsize::End(lines));
        }
        let align = match words.align {
            _ if words.width.is_none() => None,
            TextAlign::Left => Some(Align::Left),
            TextAlign::Center => Some(Align::Center),
            TextAlign::Right => Some(Align::Right),
        };
        let attrs = Attrs::new()
            .family(Family::Name(FONT))
            .weight(Weight(words.weight));
        buffer.set_text(&clean, &attrs, Shaping::Advanced, align);
        buffer.shape_until_scroll(&mut self.system, false);

        let mut block = Block {
            glyphs: Vec::new(),
            width: 0,
            height: 0,
            lines: 0,
        };
        for run in buffer.layout_runs().take(usize::from(words.lines)) {
            // `as` keeps within the limits of an i32.
            let width = libm::ceilf(run.line_w) as i32;
            block.width = block.width.max(width);
            block.height = block.height.saturating_add(line);
            block.lines = block.lines.saturating_add(1);
            for glyph in run.glyphs {
                let place = glyph.physical((0.0, libm::roundf(run.line_y)), 1.0);
                block.glyphs.push((place.cache_key, place.x, place.y));
            }
        }
        block
    }

    /// Calls `put` with the place of every pixel of the glyph relative to where it stands, and how much it is covered.
    pub fn pixels(&mut self, glyph: CacheKey, mut put: impl FnMut(i32, i32, u8)) {
        if self.swash.image_cache.len() >= GLYPHS || self.pixels >= PIXELS {
            self.swash.image_cache.clear();
            self.pixels = 0;
        }
        let new = !self.swash.image_cache.contains_key(&glyph);
        let Some(image) = self.swash.get_image(&mut self.system, glyph) else {
            return;
        };
        if new {
            self.pixels = self.pixels.saturating_add(image.data.len());
        }
        // The font has no colours, so there is nothing but masks.
        if image.content != SwashContent::Mask || image.placement.width == 0 {
            return;
        }
        let width = usize::try_from(image.placement.width).unwrap_or(usize::MAX);
        for (row, line) in (0i32..).zip(image.data.chunks(width)) {
            for (column, cover) in (0i32..).zip(line) {
                if *cover > 0 {
                    put(
                        image.placement.left + column,
                        row - image.placement.top,
                        *cover,
                    );
                }
            }
        }
    }
}
