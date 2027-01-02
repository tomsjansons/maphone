//! A page with a button that reacts, and a second thread that wakes the window:
//! `cargo run -p window --example page -- [a30|modern|fill] [SECONDS]`. After so many seconds it closes itself.
use std::{
    env,
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use ui::{Frame, Picture, Screen, Tone, Ui, button, column, field, heading, list, text};
use window::{Desktop, Event, Look, Next, Program};

#[derive(Clone, Debug)]
enum Action {
    Count,
    Typed(String),
}

struct Page {
    screen: Screen,
    /// Takes the size of the window, as the controls do.
    fill: bool,
    ui: Ui,
    frame: Frame<Action>,
    taps: u32,
    typed: String,
    seconds: Arc<AtomicU32>,
    end: Option<u32>,
}

impl Page {
    fn lay_out(&mut self) {
        let seconds = self.seconds.load(Ordering::Relaxed);
        let lines = (1..=30).map(|n| text(format!("Line {n}"))).collect();
        let tree = column(vec![
            heading("Window"),
            text(format!("Open for {seconds} s")),
            button(format!("Tapped {} times", self.taps), Action::Count).fill(Tone::Accept),
            field("Name", self.typed.clone(), Action::Typed),
            list(lines).grow(),
        ])
        .padding(16, 16)
        .gap(12);
        self.frame = self.ui.show(&self.screen, tree);
    }
}

impl Program for Page {
    fn event(&mut self, event: Event) -> Next {
        println!("{event:?}");
        match event {
            Event::Input(input) => match self.ui.input(&mut self.frame, input) {
                Some(Action::Count) => self.taps += 1,
                Some(Action::Typed(text)) => self.typed = text,
                // It may look different all the same, as what is pressed does.
                None => return Next::Draw,
            },
            Event::Size {
                width,
                height,
                scale,
            } => {
                if !self.fill {
                    return Next::Wait;
                }
                self.screen = Screen {
                    width,
                    height,
                    scale,
                    ..self.screen
                };
            }
            Event::Woken => {
                let seconds = self.seconds.load(Ordering::Relaxed);
                if self.end.is_some_and(|end| seconds >= end) {
                    return Next::Close;
                }
            }
            Event::Power => return Next::Wait,
            Event::Close => return Next::Close,
        }
        self.lay_out();
        Next::Draw
    }

    fn draw(&mut self) -> Picture {
        let start = Instant::now();
        let picture = self.ui.draw(&self.frame);
        println!("drawn in {:?}", start.elapsed());
        picture
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = env::args().skip(1);
    let kind = words.next().unwrap_or_else(|| "a30".into());
    let screen = match kind.as_str() {
        "modern" => Screen::MODERN,
        _ => Screen::A30,
    };
    let desktop = Desktop::open()?;
    let waker = desktop.waker();
    let seconds = Arc::new(AtomicU32::new(0));
    let clock = seconds.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            clock.fetch_add(1, Ordering::Relaxed);
            waker.wake();
        }
    });
    let mut ui = Ui::new();
    let mut page = Page {
        screen,
        fill: kind == "fill",
        frame: ui.show(&screen, column(vec![])),
        ui,
        taps: 0,
        typed: String::new(),
        seconds,
        end: words.next().map(|n| n.parse()).transpose()?,
    };
    page.lay_out();
    let look = Look {
        title: "maphOS window",
        width: screen.width,
        height: screen.height,
    };
    desktop.show(look, &mut page)?;
    println!("closed");
    Ok(())
}
