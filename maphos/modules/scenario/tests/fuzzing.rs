//! The fuzz target with the same random inputs each time.
#[test]
fn what_must_hold() {
    wire::chance::seeded(3_000, 300, scenario::fuzz);
}
