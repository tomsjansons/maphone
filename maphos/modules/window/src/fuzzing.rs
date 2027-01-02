//! Any picture in any window, painted, with a mouse that does anything.
use crate::{BESIDE, Mouse, Pointer, View};
use alloc::vec;
use ui::{Input, Picture};
use wire::chance::Bytes;

/// The fuzz target. Panics when a rule is broken.
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    any_size(&mut bytes);

    let mut size = |n: u8| (u32::from(bytes.below(n)), u32::from(bytes.below(n)));
    let (picture, window) = (size(24), size(80));
    let view = View::new(picture, window);
    painted(&view, picture, window, bytes.byte());

    let mut pointer = Pointer::default();
    let mut down = false;
    while !bytes.is_empty() {
        let n = i32::from_be_bytes([0; 4].map(|_| bytes.byte()));
        let mouse = match bytes.below(8) {
            0 => Mouse::Down,
            1 => Mouse::Up,
            2 => Mouse::Left,
            3 => Mouse::Notches(n),
            4 => Mouse::Pixels(n),
            5 => Mouse::Moved { x: n, y: n },
            _ => Mouse::Moved {
                x: i32::from(bytes.below(90)) - 5,
                y: i32::from(bytes.below(90)) - 5,
            },
        };
        let inside = |x: i32, y: i32| {
            let is = |n: i32, size: u32| u32::try_from(n).is_ok_and(|n| n < size);
            assert!(is(x, picture.0) && is(y, picture.1), "{mouse:?} is outside");
        };
        match pointer.step(&view, mouse) {
            Some(Input::Down { x, y }) => {
                inside(x, y);
                down = true;
            }
            Some(Input::Move { .. }) => assert!(down, "moved, but not down"),
            Some(Input::Up { .. } | Input::Cancel) => {
                assert!(down, "up, but not down");
                down = false;
            }
            Some(Input::Wheel { x, y, by }) => {
                inside(x, y);
                assert!(by != 0 && (by > 0) == (n > 0) || n == 0, "{by} for {n}");
            }
            Some(other) => panic!("the mouse gave {other:?}"),
            None => assert!(!down || !matches!(mouse, Mouse::Up | Mouse::Left)),
        }
    }
}

/// Numbers of any size only mustn't break anything.
fn any_size(bytes: &mut Bytes) {
    let mut any = || {
        let n = bytes.number();
        u32::try_from(n >> (32 + n % 32)).unwrap_or(0)
    };
    let view = View::new((any(), any()), (any(), any()));
    let (x, y) = (any().cast_signed(), any().cast_signed());
    let _ = (view.to_picture(x, y), view.holds(x, y));
    let mut pointer = Pointer::default();
    for mouse in [
        Mouse::Moved { x, y },
        Mouse::Notches(x),
        Mouse::Pixels(y),
        Mouse::Notches(x),
    ] {
        pointer.step(&view, mouse);
    }
}

/// What is painted at a place is what the pointer finds there.
fn painted(view: &View, size: (u32, u32), window: (u32, u32), seed: u8) {
    // No pixel has the colour of what is beside the picture, and none the same as the one to its left. Up to seven rows look alike.
    let pixel = |n: u32| {
        let n = n % size.0 + n / size.0 / (1 + u32::from(seed) % 7) * size.0;
        let [.., r, g] = (n * 7 + u32::from(seed)).to_be_bytes();
        [r, g, 200, 255]
    };
    let picture = Picture {
        width: size.0,
        height: size.1,
        rgba: (0..size.0 * size.1).flat_map(pixel).collect(),
    };
    let mut pixels = vec![1; usize::try_from(window.0 * window.1).unwrap_or(0)];
    view.paint(&picture, &mut pixels);
    let fits = size.0 <= window.0 && size.1 <= window.1;
    let places = (0..window.1).flat_map(|y| (0..window.0).map(move |x| (x, y)));
    let mut shown = 0;
    for ((x, y), painted) in places.zip(pixels) {
        let (x, y) = (x.cast_signed(), y.cast_signed());
        let (px, py) = view.to_picture(x, y);
        let under = u32::try_from(px).ok().zip(u32::try_from(py).ok());
        let under = under.and_then(|(x, y)| picture.pixel(x, y));
        assert_eq!(view.holds(x, y), under.is_some(), "at {x} {y} of {view:?}");
        let Some(under) = under else {
            assert_eq!(painted, BESIDE, "at {x} {y} of {view:?}");
            continue;
        };
        shown += 1;
        // Shrinking mixes red and green, but 200 stays 200.
        assert_eq!(painted & 0xff, 200, "at {x} {y} of {view:?}");
        if fits {
            let exact = u32::from_be_bytes([0, under.r, under.g, under.b]);
            assert_eq!(painted, exact, "at {x} {y} of {view:?}");
        } else {
            let at = [x, y].map(i64::from);
            let at = [at[0] - view.corner[0], at[1] - view.corner[1]].map(i64::cast_unsigned);
            let mixed = mixed(&picture, view.shown.map(i64::cast_unsigned), at);
            assert_eq!(painted, mixed, "at {x} {y} of {view:?}");
        }
    }
    let area = size.0 * size.1;
    if area > 0 && window.0 * window.1 > 0 {
        assert!(shown > 0, "nothing of {view:?} can be seen");
        assert!(!fits || shown >= area, "a part of {view:?} is missing");
    }
}

/// What lies under one pixel of a picture that is shown smaller, each part by how much of it is covered. Worked out pixel by pixel,
/// and not row by row.
fn mixed(picture: &Picture, shown: [u64; 2], at: [u64; 2]) -> u32 {
    let size = [picture.width, picture.height].map(u64::from);
    // In parts of which each pixel of the picture has `shown`, and each one shown has `size`.
    let covered = |i: usize, n: u64| {
        let from = (n * shown[i]).max(at[i] * size[i]);
        let to = ((n + 1) * shown[i]).min((at[i] + 1) * size[i]);
        to.saturating_sub(from)
    };
    let all = size[0] * size[1];
    let mut sums = [all / 2; 3];
    for y in 0..picture.height {
        for x in 0..picture.width {
            let part = covered(0, x.into()) * covered(1, y.into());
            if let Some(pixel) = picture.pixel(x, y) {
                sums[0] += part * u64::from(pixel.r);
                sums[1] += part * u64::from(pixel.g);
                sums[2] += part * u64::from(pixel.b);
            }
        }
    }
    let [r, g, b] = sums.map(|sum| u8::try_from(sum / all).unwrap_or(255));
    u32::from_be_bytes([0, r, g, b])
}
