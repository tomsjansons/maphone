//! The program `test-screen`. Everything in it is from `screen-program`.
use crate::TestScreen;
use screen_program::shell::Names;
use std::process::ExitCode;

/// Who this program is.
pub const NAMES: Names = Names {
    program: "test-screen",
    other: "phone",
    own: "screen",
};

/// Runs until it is killed.
pub fn main() -> ExitCode {
    screen_program::shell::main(NAMES, TestScreen::default())
}
