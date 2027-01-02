//! The fuzz target with seeded bytes. Only a few, as all rules are checked after each step, and that is slow in a debug build. The short round of
//! `maphos/check` tries more. So does `RUNS=200`.
use ui::Ui;

#[test]
fn fuzz_some() {
    let runs = std::env::var("RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok());
    let mut ui = Some(Ui::new());
    wire::chance::seeded(runs.unwrap_or(5), 300, |data| {
        // A panic ends the test, so it is always given back.
        ui = ui.take().map(|ui| controls::fuzz_with(ui, data));
    });
}
