//! Pictures of the pages: three small ones are compared with stored ones, and all of them can be written to look at.
mod common;
use common::*;
use device_api::*;
use phone_api::*;
use std::fs;
use std::path::Path;
use ui::{Picture, Screen, Theme};

/// Half as large as the A30, so that the files stay small.
const SMALL: Screen = Screen {
    width: 270,
    height: 566,
    scale: 75,
    ..Screen::A30
};

fn read(file: &[u8]) -> Picture {
    let decoder = png::Decoder::new(std::io::Cursor::new(file));
    let mut reader = decoder.read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgb).unwrap();
    let rgba = rgb.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]);
    Picture {
        width: info.width,
        height: info.height,
        rgba: rgba.collect(),
    }
}

/// To store new ones: `RENEW_PICTURES=1 cargo test -p test-screen --test pictures`, then look at them before the commit.
fn compare_with(name: &str, mut test: Test) {
    let picture = test.0.picture();
    let stored = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/pictures/{name}.png"));
    if std::env::var_os("RENEW_PICTURES").is_some() {
        fs::write(&stored, picture.png()).unwrap();
        return;
    }
    if fs::read(&stored).is_ok_and(|file| read(&file) == picture) {
        return;
    }
    let new = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
    fs::write(&new, picture.png()).unwrap();
    panic!(
        "the picture has changed.\n  stored: {}\n  now:    {}\nIf it should: RENEW_PICTURES=1 cargo test -p test-screen --test pictures",
        stored.display(),
        new.display()
    );
}

#[test]
fn a_call_that_waits() {
    compare_with("two-calls-light", Test::on(SMALL, two_calls()));
}

#[test]
fn texts_in_the_dark() {
    let mut test = Test::on(SMALL.theme(Theme::DARK), some_texts());
    test.tap("Texts with Dad");
    test.tap("Message");
    test.type_text("On my way");
    compare_with("texts-dark", test);
}

#[test]
fn home() {
    compare_with("home-light", Test::on(SMALL, some_texts()));
}

/// Every page, with what is put on it after the snapshot.
fn all_pages() -> Vec<(&'static str, Snapshot, Vec<&'static str>)> {
    let mum = |state| calling([call(1, "Mum", MUM, state)]);
    let absent = Snapshot {
        clock: None,
        battery: None,
        network: None,
        devices: Devices::all(Presence::Missing),
        ..quiet()
    };
    let problem = Problem {
        id: ProblemId(1),
        action: Action::SendText,
        why: Why::Device(Error::NoNetwork),
    };
    let problems = Snapshot {
        problems: vec![problem],
        ..some_texts()
    };
    let held = calling([
        call(1, "Anna", ANNA, ShownState::OnHold { seconds: 75 }),
        call(2, "Mum", MUM, ShownState::Active { seconds: 10 }),
    ]);
    let mut three = held.clone();
    let dad = call(3, "Dad", DAD, ShownState::RingingHere);
    three.calls.push(dad);
    let off = Snapshot {
        power: Power::Off,
        ..quiet()
    };
    vec![
        ("home", some_texts(), vec![]),
        ("home-absent", absent, vec![]),
        ("home-problem", problems, vec![]),
        ("dialer", quiet(), vec!["Dialer", "+", "3", "7", "1"]),
        ("call-starting", mum(ShownState::Starting), vec![]),
        ("call-ringing-there", mum(ShownState::RingingThere), vec![]),
        ("call-ringing-here", mum(ShownState::RingingHere), vec![]),
        (
            "call-active",
            mum(ShownState::Active { seconds: 10 }),
            vec![],
        ),
        (
            "call-keys",
            mum(ShownState::Active { seconds: 10 }),
            vec!["Keys"],
        ),
        (
            "call-on-hold",
            mum(ShownState::OnHold { seconds: 10 }),
            vec![],
        ),
        ("call-waiting", two_calls(), vec![]),
        ("call-two", held, vec![]),
        ("call-three-keys", three, vec!["Keys"]),
        (
            "call-ended",
            ended(Some(EndReason::HungUpThere), Some(10)),
            vec![],
        ),
        (
            "call-missed",
            ended(Some(EndReason::HungUpThere), None),
            vec![],
        ),
        ("texts", some_texts(), vec!["Texts with Dad", "Message"]),
        ("off", off, vec![]),
    ]
}

/// All rules hold on each page. With `PICTURES=<folder>` they are also drawn into it.
#[test]
fn every_page_on_every_screen() {
    let folder = std::env::var_os("PICTURES");
    let sizes = [("a30", Screen::A30), ("modern", Screen::MODERN)];
    let themes = [("light", Theme::LIGHT), ("dark", Theme::DARK)];
    for (size, screen) in sizes {
        for (theme, colours) in themes {
            let check = |name: &str, mut test: Test| {
                assert_eq!(test.0.frame().violations(), [], "{name} {size} {theme}");
                if let Some(folder) = &folder {
                    let file = Path::new(folder).join(format!("{name}-{size}-{theme}.png"));
                    fs::write(file, test.0.picture().png()).unwrap();
                }
            };
            let screen = screen.theme(colours);
            for (name, shown, taps) in all_pages() {
                let mut test = Test::on(screen, shown);
                for label in taps {
                    test.tap(label);
                }
                check(name, test);
            }
            let mut test = Test::on(screen, quiet());
            test.0.step(screen_program::Event::Lost);
            check("no-connection", test);
        }
    }
}
