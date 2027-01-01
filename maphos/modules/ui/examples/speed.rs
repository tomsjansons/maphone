//! How long a full screen takes: `cargo run -p ui --example speed`, with and without `--release`.
#[path = "../tests/common/mod.rs"]
mod common;
use std::time::Instant;
use ui::*;

fn main() {
    let time = |what: &str, runs: u32, mut run: Box<dyn FnMut() + '_>| {
        let start = Instant::now();
        (0..runs).for_each(|_| run());
        println!(
            "  {what:<28} {:>8.2} ms",
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs)
        );
    };
    time("reading the font", 5, Box::new(|| drop(Ui::new())));
    for screen in [Screen::A30, Screen::MODERN] {
        println!("{}x{}", screen.width, screen.height);
        let mut ui = Ui::new();
        let mut frame = ui.show(&screen, common::texts("Jā"));
        time("first picture", 1, Box::new(|| drop(ui.draw(&frame))));
        time(
            "tree to layout",
            20,
            Box::new(|| frame = ui.show(&screen, common::texts("Jā"))),
        );
        time("picture", 20, Box::new(|| drop(ui.draw(&frame))));
        time("tree with style", 20, Box::new(|| drop(frame.tree(true))));
        let picture = ui.draw(&frame);
        time("PNG", 5, Box::new(|| drop(picture.png())));
    }
}
