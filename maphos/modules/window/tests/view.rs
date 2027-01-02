//! Where the picture lies, and what is seen of it.
use ui::Picture;
use window::{BESIDE, View};

const A30: (u32, u32) = (540, 1132);

/// Grey, one number for each pixel.
fn grey(width: u32, pixels: &[u8]) -> Picture {
    Picture {
        width,
        height: u32::try_from(pixels.len()).unwrap() / width,
        rgba: pixels.iter().flat_map(|n| [*n, *n, *n, 255]).collect(),
    }
}

fn painted(picture: &Picture, window: (u32, u32)) -> Vec<u32> {
    let mut pixels = vec![0; usize::try_from(window.0 * window.1).unwrap()];
    View::new((picture.width, picture.height), window).paint(picture, &mut pixels);
    // Only blue, as it is grey.
    let blue = |n: u32| if n == BESIDE { 999 } else { n & 0xff };
    pixels.into_iter().map(blue).collect()
}

#[test]
fn pixel_by_pixel_when_there_is_room() {
    let view = View::new(A30, A30);
    assert_eq!(view.to_picture(0, 0), (0, 0));
    assert_eq!(view.to_picture(539, 1131), (539, 1131));
    // In the middle of a larger window.
    let view = View::new(A30, (800, 1400));
    assert_eq!(view.to_picture(130, 134), (0, 0));
    assert!(view.holds(130, 134) && !view.holds(129, 134) && !view.holds(130, 133));
    assert_eq!(view.to_picture(129, 133), (-1, -1));
}

#[test]
fn twice_as_large_with_200_percent() {
    let view = View::new(A30, (1080, 2264));
    assert_eq!(view.to_picture(1079, 2263), (539, 1131));
    assert_eq!(view.to_picture(1, 1), (0, 0));
    let picture = grey(2, &[1, 2]);
    assert_eq!(painted(&picture, (4, 2)), [1, 1, 2, 2, 1, 1, 2, 2]);
    // Not three and a half times, as that wouldn't be sharp.
    assert_eq!(painted(&picture, (3, 1)), [1, 2, 999]);
}

#[test]
fn all_of_a_phone_that_is_too_high() {
    let view = View::new((1080, 2400), (1920, 1000));
    // 450 wide, in the middle.
    assert!(!view.holds(734, 0) && view.holds(735, 0));
    assert!(view.holds(1184, 999) && !view.holds(1185, 999));
    assert_eq!(view.to_picture(735, 0), (0, 0));
    assert_eq!(view.to_picture(1184, 999), (1077, 2397));
}

#[test]
fn shrunk_pixels_are_mixed_by_how_much_is_covered() {
    assert_eq!(painted(&grey(2, &[0, 100, 100, 200]), (1, 1)), [100]);
    // One and a half pixels each.
    assert_eq!(painted(&grey(3, &[30, 60, 90]), (2, 1)), [40, 80]);
    // Two pixels each, in a column that can't get narrower. The same in a row that can't get lower.
    let line = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
    let beside = |n| [999, 999, n, 999, 999];
    let column = [15, 35, 55, 75, 95].map(beside).concat();
    assert_eq!(painted(&grey(1, &line), (5, 5)), column);
    let row = [[999; 5], [999; 5], [15, 35, 55, 75, 95], [999; 5], [999; 5]];
    assert_eq!(painted(&grey(10, &line), (5, 5)), row.concat());
}

#[test]
fn nothing_to_see_breaks_nothing() {
    assert_eq!(painted(&grey(1, &[]), (2, 1)), [999, 999]);
    assert!(painted(&grey(1, &[7]), (0, 0)).is_empty());
    // Not the picture it was made for.
    let mut pixels = [0; 4];
    View::new((2, 2), (2, 2)).paint(&grey(1, &[7]), &mut pixels);
    assert_eq!(pixels, [BESIDE; 4]);
}
