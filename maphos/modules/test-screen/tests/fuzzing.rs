//! The fuzz target with seeded bytes. More with `RUNS=20000`.
use ui::Ui;

#[test]
fn fuzz_some() {
    let runs = std::env::var("RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok());
    let mut ui = Some(Ui::new());
    wire::chance::seeded(runs.unwrap_or(60), 1500, |data| {
        // A panic ends the test, so it is always given back.
        ui = ui.take().map(|ui| test_screen::fuzz_with(ui, data));
    });
}
