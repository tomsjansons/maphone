//! Mouse and keys of a laptop, as the finger and keys that `ui` knows.
use crate::view::View;
use ui::{Input, Key};

/// What the mouse did. Places are in real pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    /// It is here now.
    Moved {
        /// From the left.
        x: i32,
        /// From the top.
        y: i32,
    },
    /// The left button.
    Down,
    /// The same.
    Up,
    /// It isn't in the window any more.
    Left,
    /// The wheel, in thousandths of a notch. Positive shows what is further down.
    Notches(i32),
    /// Two fingers on a touchpad, in thousandths of a pixel. The same direction.
    Pixels(i32),
}

/// The mouse as a finger: it touches only while the left button is down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    at: Option<(i32, i32)>,
    down: bool,
    /// Scrolling that was too little for a pixel, in thousandths.
    rest: i64,
}

impl Pointer {
    /// `view` is what can be seen in the window now.
    pub fn step(&mut self, view: &View, mouse: Mouse) -> Option<Input> {
        let (high, shown) = view.heights();
        match mouse {
            Mouse::Moved { x, y } => {
                let before = self.at.replace((x, y)).map(|(x, y)| view.to_picture(x, y));
                let (x, y) = view.to_picture(x, y);
                (self.down && before != Some((x, y))).then_some(Input::Move { x, y })
            }
            Mouse::Down => {
                let (x, y) = self.inside(view)?;
                self.down = true;
                Some(Input::Down { x, y })
            }
            Mouse::Up => {
                let (x, y) = self.at?;
                let (x, y) = view.to_picture(x, y);
                core::mem::take(&mut self.down).then_some(Input::Up { x, y })
            }
            Mouse::Left => {
                self.at = None;
                core::mem::take(&mut self.down).then_some(Input::Cancel)
            }
            // The same share of a phone for each of its sizes: 70 pixels on the A30.
            Mouse::Notches(n) => self.wheel(view, i64::from(n) * high / 16),
            Mouse::Pixels(n) => self.wheel(view, i64::from(n) * high / shown),
        }
    }

    fn inside(&self, view: &View) -> Option<(i32, i32)> {
        let (x, y) = self.at.filter(|(x, y)| view.holds(*x, *y))?;
        Some(view.to_picture(x, y))
    }

    fn wheel(&mut self, view: &View, by: i64) -> Option<Input> {
        let (x, y) = self.inside(view)?;
        let by = self.rest + by;
        self.rest = by % 1000;
        let by = i32::try_from(by / 1000).unwrap_or(if by < 0 { i32::MIN } else { i32::MAX });
        (by != 0).then_some(Input::Wheel { x, y, by })
    }
}

/// A key that went down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press<'a> {
    /// If it is one that isn't text. With Shift, Tab is still [`Key::Tab`].
    pub key: Option<Key>,
    /// The text it gives in the layout of the laptop.
    pub text: Option<&'a str>,
    /// Shift is held.
    pub shift: bool,
    /// Ctrl, Alt or the key of the desktop is held. Not AltGr, which is for letters.
    pub command: bool,
    /// It was down already, and is held.
    pub again: bool,
}

/// Whether the key that stands for the power button of a phone was pressed: F12, alone. Held, it counts once.
pub fn is_power(f12: bool, press: Press) -> bool {
    f12 && !press.shift && !press.command && !press.again
}

/// What a key means. Nothing for those that `ui` has no use for.
pub fn key(press: Press) -> Option<Input> {
    if press.command {
        return None;
    }
    match press.key {
        Some(Key::Tab) if press.shift => Some(Input::Key(Key::BackTab)),
        // Held a little too long, Enter mustn't tap what comes next.
        Some(Key::Enter | Key::Escape) if press.again => None,
        Some(key) => Some(Input::Key(key)),
        None => press
            .text
            .filter(|text| !text.is_empty() && !text.contains(char::is_control))
            .map(|text| Input::Text(text.into())),
    }
}
