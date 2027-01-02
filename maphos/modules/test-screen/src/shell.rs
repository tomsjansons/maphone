//! The program `test-screen`. Everything in it is from `screen-program`.
use crate::TestScreen;
use screen_program::shell::{Look, Names};
use std::process::ExitCode;

/// Who this program is.
pub const NAMES: Names = Names {
    program: "test-screen",
    other: "phone",
    own: "screen",
    look: Look::Device {
        title: "maphOS phone",
    },
};

/// Runs until it is killed, or its window is closed.
pub fn main() -> ExitCode {
    screen_program::shell::main(NAMES, TestScreen::default())
}
