//! The fuzz target with seeded bytes.
#[test]
fn fuzz_some() {
    wire::chance::seeded(4_000, 500, world::fuzz);
}
