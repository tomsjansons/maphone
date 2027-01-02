//! The program in a window: one more source of input, and one more that wants pictures.
use crate::shell::{Look, Running};
use crate::{App, Program};
use sim_api::{Key, ScreenCommand};
use std::eprintln;
use std::string::{String, ToString};
use std::time::Duration;
use ui::{Picture, Screen};
use window::{Desktop, Error, Event, Next};

/// What the program ends with when its window is gone. If the desktop has ended, it has closed the window, and whoever waits for that must
/// do the same as if somebody had.
pub fn ended(program: &str, window: Result<(), Error>) -> Result<(), String> {
    match window {
        Err(why @ Error::Gone) => {
            eprintln!("{program}: {why}");
            Ok(())
        }
        other => other.map_err(|why| why.to_string()),
    }
}

/// Comes back when the window is closed.
pub fn show<A: App>(mut running: Running<A>, screen: &Screen) -> Result<(), Error> {
    let desktop = Desktop::open()?;
    let waker = desktop.waker();
    running.on_event(move || waker.wake());
    let (title, width, height) = match running.names.look {
        Look::Device { title } => (title, screen.width, screen.height),
        Look::Filled {
            title,
            width,
            height,
        } => (title, width, height),
    };
    let look = window::Look {
        title,
        width,
        height,
    };
    let mut windowed = Windowed {
        running,
        drawn: None,
    };
    desktop.show(look, &mut windowed)
}

struct Windowed<A: App> {
    running: Running<A>,
    /// The [`Program::revision`] that can be seen.
    drawn: Option<u64>,
}

impl<A: App> window::Program for Windowed<A> {
    fn event(&mut self, event: Event) -> Next {
        match event {
            Event::Input(input) => self.running.input(input),
            // The controls have none, and then it does nothing.
            Event::Power => _ = self.running.command(ScreenCommand::Press(Key::Power)),
            Event::Size {
                width,
                height,
                scale,
            } => {
                if matches!(self.running.names.look, Look::Filled { .. }) {
                    self.running.program().resize(width, height, scale);
                }
            }
            Event::Woken => {}
            Event::Close => return Next::Close,
        }
        // Whatever it was, messages may have come before anybody could be woken.
        while self.running.next(Some(Duration::ZERO)) {}
        if self.drawn == Some(self.running.program().revision()) {
            Next::Wait
        } else {
            Next::Draw
        }
    }

    fn draw(&mut self) -> Picture {
        let program: &mut Program<A> = self.running.program();
        self.drawn = Some(program.revision());
        program.picture()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_that_ends_has_closed_the_window() {
        assert_eq!(ended("controls", Ok(())), Ok(()));
        assert_eq!(ended("controls", Err(Error::Gone)), Ok(()));
        let broken = ended("controls", Err(Error::Failed("no memory".into())));
        assert_eq!(broken, Err("the window failed: no memory".into()));
    }
}
