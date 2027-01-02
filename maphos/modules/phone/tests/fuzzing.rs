//! The fuzz target with seeded bytes.
#[test]
fn fuzz_some() {
    wire::chance::seeded(300, 600, phone::fuzz);
}
