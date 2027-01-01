//! Pictures compared with stored ones, and what makes a picture.
mod common;
use common::*;
use std::fs;
use std::path::Path;
use ui::*;

/// Half as large as the A30, so that the files stay small.
const SMALL: Screen = Screen {
    width: 270,
    height: 566,
    scale: 75,
    ..Screen::A30
};

fn read(file: &[u8]) -> Picture {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .unwrap();
    let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgb).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    let rgba = rgb.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]);
    Picture {
        width: info.width,
        height: info.height,
        rgba: rgba.collect(),
    }
}

/// To store new ones: `RENEW_PICTURES=1 cargo test -p ui --test pictures`, then look at them before the commit.
fn compare_with(name: &str, picture: &Picture) {
    let stored = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/pictures/{name}.png"));
    if std::env::var_os("RENEW_PICTURES").is_some() {
        fs::write(&stored, picture.png()).unwrap();
        return;
    }
    let same = fs::read(&stored).is_ok_and(|file| read(&file) == *picture);
    if !same {
        let new = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
        fs::write(&new, picture.png()).unwrap();
        panic!(
            "the picture has changed.\n  stored: {}\n  now:    {}\nIf it should: RENEW_PICTURES=1 cargo test -p ui --test pictures",
            stored.display(),
            new.display()
        );
    }
}

#[test]
fn a_call() {
    let mut ui = Ui::new();
    let frame = ui.show(&SMALL, call());
    compare_with("call-light", &ui.draw(&frame));
}

#[test]
fn texts_in_the_dark() {
    let mut ui = Ui::new();
    let screen = SMALL.theme(Theme::DARK);
    let mut frame = ui.show(&screen, texts("Jau braucu"));
    // Scrolled half an entry, so that some are cut off, and with the focus in the field.
    ui.input(
        &mut frame,
        Input::Wheel {
            x: 100,
            y: 200,
            by: 100,
        },
    );
    ui.tap(&mut frame, &sim_api::Target::Label("Message".into()))
        .unwrap();
    compare_with("texts-dark", &ui.draw(&frame));
}

#[test]
fn the_same_input_gives_the_same_pixels() {
    // One that has drawn other things before, and one that hasn't.
    let mut used = Ui::new();
    for screen in [Screen::A30, SMALL.theme(Theme::DARK)] {
        let frame = used.show(&screen, texts("Ķēniņš"));
        used.draw(&frame);
    }
    used.forget();
    let mut fresh = Ui::new();
    let (one, other) = (used.show(&SMALL, call()), fresh.show(&SMALL, call()));
    assert!(used.draw(&one) == fresh.draw(&other));
}

#[test]
fn png_can_be_read_by_others() {
    let mut ui = Ui::new();
    for (width, height) in [(1, 1), (3, 200), (200, 3)] {
        let screen = Screen {
            width,
            height,
            ..SMALL
        };
        let frame = ui.show(&screen, call());
        let picture = ui.draw(&frame);
        assert!(read(&picture.png()) == picture);
    }
}

#[test]
fn all_letters_are_in_the_font() {
    // A letter that is missing looks like the box for one that surely is.
    let mut ui = Ui::new();
    let screen = Screen {
        width: 60,
        height: 60,
        scale: 200,
        ..Screen::A30
    };
    let mut look = |letter: char| {
        let frame = ui.show(&screen, text::<()>(letter));
        ui.draw(&frame)
    };
    let missing = look('\u{e123}');
    let latvian = "āčēģīķļņōŗšūžĀČĒĢĪĶĻŅŌŖŠŪŽ";
    for letter in (' '..='~')
        .chain(latvian.chars())
        .chain("–—…„“”‘’«»€°§×✓←→↑↓".chars())
    {
        assert!(look(letter) != missing, "{letter}");
    }
}

#[test]
fn a_screen_that_is_off_is_black() {
    let mut ui = Ui::new();
    let screen = Screen { on: false, ..SMALL };
    let mut frame = ui.show(&screen, call());
    assert!(ui.draw(&frame).rgb().all(|pixel| pixel == 0));
    let tree = frame.tree(true);
    assert!(!tree.on && tree.root.children.is_empty());
    assert!(
        ui.tap(&mut frame, &sim_api::Target::Label("Answer".into()))
            .is_err()
    );
}
