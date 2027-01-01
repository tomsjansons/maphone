//! The fuzz target with seeded bytes.
#[test]
fn fuzz_some() {
    let runs = std::env::var("RUNS").map_or(3_000, |runs| runs.parse().unwrap());
    let mut ui = ui::Ui::new();
    wire::chance::seeded(runs, 400, |data| ui::fuzz_with(&mut ui, data));
    // And some with nothing remembered.
    wire::chance::seeded(5, 400, ui::fuzz);
}
