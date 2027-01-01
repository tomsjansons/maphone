//! Targets with a known answer, to test the fuzzing itself.

use crate::Target;

pub const EXAMPLES: &[Target] = &[
    Target {
        name: "example-good",
        run: good,
        short_runs: 50_000,
    },
    Target {
        name: "example-bug",
        run: bug,
        short_runs: 500_000,
    },
    Target {
        name: "example-overflow",
        run: overflow,
        short_runs: 50_000,
    },
    Target {
        name: "example-endless",
        run: endless,
        short_runs: 50_000,
    },
];

/// Follows a door through its states. Nothing is wrong with it.
fn good(data: &[u8]) {
    assert!(steps(data) <= DOOR.len());
}

/// The same, but it can't bear an open door. Six right bytes must come in a row. Without
/// looking at which code runs, that is hopeless to hit: one in 256^6.
fn bug(data: &[u8]) {
    assert!(steps(data) < DOOR.len(), "the door is open");
}

const DOOR: &[u8; 6] = b"OpenIt";

/// How many steps towards the open door. Every wrong byte goes back to the start.
fn steps(data: &[u8]) -> usize {
    let mut done = 0;
    for byte in data {
        // Written out, because the fuzzer sees progress by which branch is taken.
        done = match (done, *byte) {
            (0, b'O') => 1,
            (1, b'p') => 2,
            (2, b'e') => 3,
            (3, b'n') => 4,
            (4, b'I') => 5,
            (5, b't') => return 6,
            _ => 0,
        };
    }
    done
}

/// Calls itself until the stack is used up. That is no panic: the program is killed.
fn overflow(data: &[u8]) {
    #[allow(unconditional_recursion)]
    fn deeper(depth: u64) -> u64 {
        std::hint::black_box(deeper(std::hint::black_box(depth + 1)) + 1)
    }
    if data.first() == Some(&b'!') {
        deeper(0);
    }
}

/// Never comes back.
fn endless(data: &[u8]) {
    while data.first() == Some(&b'!') {
        std::hint::spin_loop();
    }
}
