//! Mouse and keys become what `ui` takes.
use ui::{Input, Key};
use window::{Mouse, Pointer, Press, View, is_power, key};

/// What came out, one after the other.
fn all(view: &View, mouse: &[Mouse]) -> Vec<Input> {
    let mut pointer = Pointer::default();
    let steps = mouse.iter().filter_map(|mouse| pointer.step(view, *mouse));
    steps.collect()
}

const fn to(x: i32, y: i32) -> Mouse {
    Mouse::Moved { x, y }
}

#[test]
fn touches_only_with_the_button_down() {
    // Half as large, 20 from the left.
    let view = View::new((100, 200), (90, 100));
    let mouse = [
        to(21, 2),
        to(30, 10),
        Mouse::Down,
        to(31, 10),
        to(31, 10),
        to(0, 10),
        Mouse::Up,
        to(40, 10),
        Mouse::Up,
    ];
    assert_eq!(
        all(&view, &mouse),
        [
            Input::Down { x: 20, y: 20 },
            Input::Move { x: 22, y: 20 },
            Input::Move { x: -40, y: 20 },
            Input::Up { x: -40, y: 20 },
        ]
    );
}

#[test]
fn beside_the_picture_nothing_is_touched() {
    let view = View::new((100, 200), (90, 100));
    let mouse = [
        Mouse::Down,
        to(19, 10),
        Mouse::Down,
        Mouse::Notches(1000),
        to(30, 10),
        Mouse::Up,
    ];
    assert_eq!(all(&view, &mouse), []);
}

#[test]
fn a_mouse_that_leaves_taps_nothing() {
    let view = View::new((9, 9), (9, 9));
    let mouse = [to(1, 1), Mouse::Down, Mouse::Left, Mouse::Up, Mouse::Down];
    assert_eq!(
        all(&view, &mouse),
        [Input::Down { x: 1, y: 1 }, Input::Cancel]
    );
}

#[test]
fn wheel_and_touchpad() {
    let by = |view: &View, mouse: &[Mouse]| -> Vec<i32> {
        let mouse = [&[to(20, 20)], mouse].concat();
        let by = |input| match input {
            Input::Wheel { by, .. } => by,
            other => panic!("{other:?}"),
        };
        all(view, &mouse).into_iter().map(by).collect()
    };
    let whole = View::new((540, 1132), (540, 1132));
    assert_eq!(
        by(&whole, &[Mouse::Notches(1000), Mouse::Notches(-2000)]),
        [70, -140]
    );
    // Small steps add up.
    assert_eq!(by(&whole, &[Mouse::Pixels(400); 5]), [1, 1]);
    // The content stays under the fingers when it is shrunk.
    let half = View::new((540, 1132), (540, 566));
    let mouse = [to(200, 20), Mouse::Pixels(3000)];
    assert_eq!(by(&half, &mouse), [6]);
}

#[test]
fn keys() {
    let plain = Press::default();
    let text = |text| Press {
        text: Some(text),
        ..plain
    };
    let named = |key, text| Press {
        key: Some(key),
        text: Some(text),
        ..plain
    };
    assert_eq!(key(text("ā")), Some(Input::Text("ā".into())));
    assert_eq!(key(text(" ")), Some(Input::Text(" ".into())));
    assert_eq!(key(plain), None);
    assert_eq!(key(text("")), None);
    assert_eq!(key(text("\u{7f}")), None);

    let command = Press {
        command: true,
        ..text("c")
    };
    assert_eq!(key(command), None);

    let enter = named(Key::Enter, "\r");
    assert_eq!(key(enter), Some(Input::Key(Key::Enter)));
    let held = |press| Press {
        again: true,
        ..press
    };
    assert_eq!(key(held(enter)), None);
    let backspace = named(Key::Backspace, "\u{8}");
    assert_eq!(key(held(backspace)), Some(Input::Key(Key::Backspace)));
    assert_eq!(key(held(text("a"))), Some(Input::Text("a".into())));

    let tab = named(Key::Tab, "\t");
    assert_eq!(key(tab), Some(Input::Key(Key::Tab)));
    let back = Press { shift: true, ..tab };
    assert_eq!(key(back), Some(Input::Key(Key::BackTab)));
}

#[test]
fn the_power_button() {
    let press = Press::default();
    assert!(is_power(true, press) && !is_power(false, press));
    for other in [
        Press {
            again: true,
            ..press
        },
        Press {
            command: true,
            ..press
        },
        Press {
            shift: true,
            ..press
        },
    ] {
        assert!(!is_power(true, other), "{other:?}");
    }
    // It gives no text and is no other key.
    assert_eq!(key(press), None);
}
