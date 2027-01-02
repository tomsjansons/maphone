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
    // No pixel has the colour of what is beside the picture, and no neighbour its own.
    let pixel = |n: u32| {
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
        }
    }
    let area = size.0 * size.1;
    if area > 0 && window.0 * window.1 > 0 {
        assert!(shown > 0, "nothing of {view:?} can be seen");
        assert!(!fits || shown >= area, "a part of {view:?} is missing");
    }
}
