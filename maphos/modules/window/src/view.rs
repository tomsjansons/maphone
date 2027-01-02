//! Where a picture lies in a window, and which of its pixels is under the mouse.
use alloc::{vec, vec::Vec};
use ui::Picture;

/// The colour of what the picture leaves free, as `0x00RRGGBB`.
pub const BESIDE: u32 = 0x0020_2020;

/// A picture in the middle of a window. All numbers are real pixels of the display.
///
/// It is shown pixel by pixel, or each pixel as a square of 2x2, 3x3 and so on if there is room. So it stays sharp. Only
/// when the window is too small for it, it is shrunk until all of it can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    picture: [i64; 2],
    window: [i64; 2],
    pub(crate) shown: [i64; 2],
    pub(crate) corner: [i64; 2],
}

impl View {
    /// Width and height of both. Above 65 535 they are taken as that.
    pub fn new(picture: (u32, u32), window: (u32, u32)) -> Self {
        // So no product below can be too large.
        let sizes = |(w, h): (u32, u32)| [w, h].map(|n| i64::from(n.min(0xffff)));
        let (picture, window) = (sizes(picture), sizes(window));
        let ([pw, ph], [ww, wh]) = (picture, window);
        let shown = if pw == 0 || ph == 0 || ww == 0 || wh == 0 {
            [0, 0]
        } else {
            match (ww / pw).min(wh / ph) {
                0 if ww * ph < wh * pw => [ww, (ph * ww / pw).max(1)],
                0 => [(pw * wh / ph).max(1), wh],
                times => [pw * times, ph * times],
            }
        };
        Self {
            picture,
            window,
            shown,
            corner: [(ww - shown[0]) / 2, (wh - shown[1]) / 2],
        }
    }

    /// The pixel of the picture under a place in the window. Next to the picture it goes on counting, so it can be negative.
    pub fn to_picture(&self, x: i32, y: i32) -> (i32, i32) {
        let to = |at: i32, i: usize| {
            let at = (i64::from(at) - self.corner[i]) * self.picture[i];
            let at = at.div_euclid(self.shown[i].max(1));
            i32::try_from(at).unwrap_or(if at < 0 { i32::MIN } else { i32::MAX })
        };
        (to(x, 0), to(y, 1))
    }

    /// Whether the picture is at this place in the window.
    pub fn holds(&self, x: i32, y: i32) -> bool {
        let is = |at: i32, i: usize| {
            (self.corner[i]..self.corner[i] + self.shown[i]).contains(&i64::from(at))
        };
        is(x, 0) && is(y, 1)
    }

    /// Width and height of the picture in the window.
    #[cfg(feature = "std")]
    pub(crate) fn size(&self) -> (u32, u32) {
        let [width, height] = self.shown.map(|n| u32::try_from(n).unwrap_or(0));
        (width, height)
    }

    /// Height of the picture, and of what is shown of it.
    pub(crate) fn heights(&self) -> (i64, i64) {
        (self.picture[1], self.shown[1].max(1))
    }

    /// Fills the window, row by row, with `0x00RRGGBB`. `picture` must have the size that was given to [`View::new`].
    pub fn paint(&self, picture: &Picture, window: &mut [u32]) {
        window.fill(BESIDE);
        let [width, _] = self.window.map(to_usize);
        let [left, top] = self.corner.map(to_usize);
        let [wide, high] = self.shown.map(to_usize);
        let (pixels, _) = picture.rgba.as_chunks::<4>();
        // Another picture than the one that this was made for would only give nonsense.
        if [picture.width, picture.height].map(i64::from) != self.picture || wide == 0 {
            return;
        }
        let row = |y: usize| {
            let start = y * to_usize(self.picture[0]);
            pixels.get(start..).unwrap_or(&[])
        };
        let lines = window.chunks_exact_mut(width).skip(top).take(high);
        let lines = lines.map(|line| line.get_mut(left..left + wide).unwrap_or_default());
        let lines = (0..).zip(lines);
        // By both, as one pixel wide can't get narrower, but all the same too high.
        if (0..2).all(|i| self.shown[i] >= self.picture[i]) {
            let times = to_usize(self.shown[0] / self.picture[0]);
            for (y, line) in lines {
                let row = row(to_usize(y) / times);
                for (x, out) in line.iter_mut().enumerate() {
                    *out = color(row.get(x / times).copied().unwrap_or_default());
                }
            }
            return;
        }
        // Smaller. Each pixel is shared out between what it lies under, which is one or two in each direction.
        let columns: Vec<_> = (0..self.picture[0]).map(|x| self.share(x)).collect();
        let all = u64::from(picture.width) * u64::from(picture.height);
        // One more, which is where the last pixel would go on.
        let mut across = vec![[0; 3]; wide + 1];
        let mut sums = vec![[0; 3]; wide];
        let mut shown = vec![BESIDE; wide];
        // The row that `across` is made from, and whether `shown` comes from nothing else. Most rows of a screen look like the
        // one above, so this saves about half of the time.
        let (mut made, mut only) = (None, false);
        for (y, line) in lines {
            // In parts of which each row of the picture has `high`, and each line `tall`.
            let (high, tall) = (self.shown[1], self.picture[1]);
            let (from, to) = (y * tall, (y + 1) * tall);
            let under = from / high..(to - 1) / high + 1;
            let row = |n| row(to_usize(n)).get(..columns.len());
            let same = under.clone().all(|n| row(n) == made);
            if !(same && only) {
                only = same;
                sums.fill([all / 2; 3]);
                for n in under {
                    if row(n) != made {
                        made = row(n);
                        squeeze(made.unwrap_or_default(), &columns, &mut across);
                    }
                    let part = ((n + 1) * high).min(to) - (n * high).max(from);
                    add(&mut sums, &across, part.unsigned_abs());
                }
                for (sum, shown) in sums.iter().zip(&mut shown) {
                    let [r, g, b] = sum.map(|sum| u8::try_from(sum / all).unwrap_or(255));
                    *shown = color([r, g, b, 255]);
                }
            }
            line.copy_from_slice(&shown);
        }
    }

    /// Where a column of the picture goes when it is shrunk: the first place, how much of it goes there, and how much to the next
    /// one. Each place gets as much in all as the picture has columns.
    fn share(&self, x: i64) -> (usize, u32, u32) {
        let (picture, shown) = (self.picture[0], self.shown[0]);
        let from = x * shown;
        let to = from / picture;
        let here = ((to + 1) * picture - from).min(shown);
        let part = |n| u32::try_from(n).unwrap_or(0);
        (to_usize(to), part(here), part(shown - here))
    }
}

/// Shares out one row of the picture.
fn squeeze(row: &[[u8; 4]], columns: &[(usize, u32, u32)], across: &mut [[u32; 3]]) {
    across.fill([0; 3]);
    for ([r, g, b, _], (to, here, next)) in row.iter().zip(columns) {
        let Some([one, other]) = across.get_mut(*to..to + 2) else {
            continue;
        };
        for (i, part) in [r, g, b].into_iter().enumerate() {
            // In all at most 255 times the width.
            one[i] += u32::from(*part) * here;
            other[i] += u32::from(*part) * next;
        }
    }
}

fn add(sums: &mut [[u64; 3]], row: &[[u32; 3]], times: u64) {
    for (sum, part) in sums.iter_mut().zip(row) {
        for i in 0..3 {
            sum[i] += u64::from(part[i]) * times;
        }
    }
}

fn color([r, g, b, _]: [u8; 4]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn to_usize(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}
