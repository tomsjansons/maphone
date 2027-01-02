//! The list of everything that is fuzzed. See README.md.

mod examples;
pub mod shrink;

/// Something to fuzz. It gets random bytes, and panics when a rule is broken.
pub struct Target {
    /// The name of the module.
    pub name: &'static str,
    /// The function of the core.
    pub run: fn(&[u8]),
    /// How many inputs the short round tries. A number and not a time, so that every round is the
    /// same. Choose it so that the target takes about a second.
    pub short_runs: u32,
}

/// The cores. A new one gets one line here, and two in Cargo.toml:
///
/// ```text
/// Target { name: "world", run: world::fuzz, short_runs: 50_000 },
/// ```
#[cfg(feature = "cores")]
pub const TARGETS: &[Target] = &[
    Target {
        name: "wire",
        run: wire::fuzz,
        short_runs: 5_000,
    },
    Target {
        name: "device-api",
        run: device_api::fuzz,
        short_runs: 6_000,
    },
    Target {
        name: "world",
        run: world::fuzz,
        short_runs: 1_500,
    },
    Target {
        name: "phone",
        run: phone::fuzz,
        short_runs: 1_000,
    },
    Target {
        name: "phone-world",
        run: phone_world::fuzz,
        short_runs: 1_000,
    },
    Target {
        name: "ui",
        run: ui::fuzz,
        short_runs: 300,
    },
    Target {
        name: "scenario",
        run: scenario::fuzz,
        short_runs: 5_000,
    },
    Target {
        name: "screen-program",
        run: screen_program::fuzz,
        short_runs: 40,
    },
    Target {
        name: "sim",
        run: sim::fuzz,
        short_runs: 5_000,
    },
    Target {
        name: "test-screen",
        run: test_screen::fuzz,
        short_runs: 40,
    },
    Target {
        name: "window",
        run: window::fuzz,
        short_runs: 5_000,
    },
    Target {
        name: "controls",
        run: controls::fuzz,
        short_runs: 40,
    },
];

/// The engine for the examples has no cores in it.
#[cfg(not(feature = "cores"))]
pub const TARGETS: &[Target] = &[];

/// Small targets that the tests of this module use. Never part of a round.
pub const EXAMPLES: &[Target] = examples::EXAMPLES;

/// Finds a core or an example by its name.
pub fn find(name: &str) -> Option<&'static Target> {
    TARGETS
        .iter()
        .chain(EXAMPLES)
        .find(|target| target.name == name)
}
