//! The program `controls`. Everything in it is from `screen-program`.
use crate::Controls;
use screen_program::shell::{Look, Names};
use std::process::ExitCode;

/// Who this program is.
pub const NAMES: Names = Names {
    program: "controls",
    other: "world",
    own: "controls",
    look: Look::Filled {
        title: "maphOS controls",
        width: 440,
        height: 900,
    },
};

/// Runs until it is killed, or its window is closed.
pub fn main() -> ExitCode {
    screen_program::shell::main(NAMES, Controls::default())
}
