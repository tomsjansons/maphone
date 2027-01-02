//! Targets with a known answer, to test the fuzzing itself.

use crate::Target;

// The two with a bug to hit mostly need under a hundred thousand inputs, and up to 500,000 were seen. That is luck, and every
// change of the code draws anew. So their limit is above it. They stop when they hit. But it is low enough that
// they aren't hit when the fuzzer can't see what it should.
pub const EXAMPLES: &[Target] = &[
    Target {
        name: "example-good",
        run: good,
        short_runs: 50_000,
    },
    Target {
        name: "example-bug",
        run: bug,
        short_runs: 2_000_000,
    },
    Target {
        name: "example-numbers",
        run: numbers,
        short_runs: 1_000_000,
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

/// The same, but it can't bear an open door. Four right bytes must come in a row. Without
/// looking at which code runs, that is hopeless to hit: one in 256^4, which is four billion.
fn bug(data: &[u8]) {
    assert!(steps(data) < DOOR.len(), "the door is open");
}

const DOOR: &[u8; 4] = b"Open";

/// How many steps towards the open door. Every wrong byte goes back to the start.
fn steps(data: &[u8]) -> usize {
    let mut done = 0;
    for byte in data {
        // Written out, because the fuzzer sees progress by which branch is taken.
        done = match (done, *byte) {
            (0, b'O') => 1,
            (1, b'p') => 2,
            (2, b'e') => 3,
            (3, b'n') => return 4,
            _ => 0,
        };
    }
    done
}

/// Breaks when two certain 16-bit numbers come in a row. Seeing branches alone doesn't help to
/// hit one of them, the fuzzer must also see how near it was.
fn numbers(data: &[u8]) {
    let is = |place: usize, wanted: u16| {
        let two = data.get(place..place + 2);
        // Kept apart, or the compiler may make one large compare out of them, which is easier.
        std::hint::black_box(two.map_or(0, |two| u16::from_le_bytes([two[0], two[1]]))) == wanted
    };
    if is(0, 0xBEEF) && is(2, 0x1234) {
        panic!("the two numbers");
    }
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
