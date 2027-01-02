//! The window itself. Everything that could be decided is asked of the core.
use crate::{Mouse, Pointer, Press, View, is_power, key};
use std::{fmt, num::NonZeroU32, rc::Rc, string::String};
use ui::{Input, Key, Picture};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    error::EventLoopError,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle},
    keyboard::{Key as WinitKey, ModifiersState, NamedKey},
    platform::wayland::WindowAttributesExtWayland,
    window::{Window, WindowId},
};

/// A program with a window.
pub trait Program {
    /// Something happened. Called on the main thread, so it should be quick.
    fn event(&mut self, event: Event) -> Next;
    /// The picture to show. Called once before the window opens, and after [`Next::Draw`]. Several of these in a row
    /// give one call, and a window that can't be seen gives none until it can.
    fn draw(&mut self) -> Picture;
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// For [`ui::Ui::input`]. Places are pixels of the picture.
    Input(Input),
    /// The window has this size now. Comes once before the first picture, and when it has changed. A phone can ignore it, as it is made to fit. Who
    /// wants to fill the window draws the next picture in this size.
    Size {
        /// In real pixels.
        width: u32,
        /// In real pixels.
        height: u32,
        /// How large the desktop shows things, in percent, as in [`ui::Screen::scale`].
        scale: u32,
    },
    /// F12, the power button of a phone.
    Power,
    /// Somebody called [`Waker::wake`].
    Woken,
    /// Somebody wants to close the window. It stays open until the answer is [`Next::Close`].
    Close,
}

/// What a program wants after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing has changed.
    Wait,
    /// The picture has changed.
    Draw,
    /// The window goes, and [`Desktop::show`] comes back.
    Close,
}

/// How a window begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look<'a> {
    /// What the desktop calls it.
    pub title: &'a str,
    /// For a display with 100 %. The desktop may give another.
    pub width: u32,
    /// The same. If this is higher than a display, the window gets lower.
    pub height: u32,
}

/// Why there is no window.
#[derive(Debug)]
pub enum Error {
    /// There is no Wayland and no X11, or it doesn't answer.
    NoDisplay(String),
    /// [`Desktop::open`] was called before in this process.
    Again,
    /// The desktop has ended, or has thrown the window out. Only with Wayland, see README.md.
    Gone,
    /// Something else, in the words of the library.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NoDisplay(why) => write!(
                f,
                "no display to show a window on. WAYLAND_DISPLAY or DISPLAY must name one that works ({why})"
            ),
            Self::Again => f.write_str("a program can connect to the desktop only once"),
            Self::Gone => f.write_str("the desktop has gone away, and the window with it"),
            Self::Failed(why) => write!(f, "the window failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

fn failed(why: impl fmt::Display) -> Error {
    Error::Failed(std::format!("{why}"))
}

/// Wakes the window from any thread.
#[derive(Clone, Debug)]
pub struct Waker(EventLoopProxy<()>);

impl Waker {
    /// The program gets [`Event::Woken`] soon. Does nothing when the window is gone.
    pub fn wake(&self) {
        let _ = self.0.send_event(());
    }
}

/// The connection to Wayland or X11. A process can try to get one once in its life, and only on its main thread.
#[derive(Debug)]
pub struct Desktop(EventLoop<()>);

impl Desktop {
    /// Connects, without a window yet. Another call is [`Error::Again`], also if the first one failed or its window is closed.
    ///
    /// # Panics
    /// If this isn't the main thread.
    pub fn open() -> Result<Self, Error> {
        let desktop = EventLoop::new().map_err(|why| match why {
            EventLoopError::RecreationAttempt => Error::Again,
            why => Error::NoDisplay(std::format!("{why}")),
        })?;
        desktop.set_control_flow(ControlFlow::Wait);
        Ok(Self(desktop))
    }

    /// For the threads of the program.
    pub fn waker(&self) -> Waker {
        Waker(self.0.create_proxy())
    }

    /// Opens the window, and comes back when it is closed.
    pub fn show(self, look: Look, program: &mut impl Program) -> Result<(), Error> {
        let mut shell = Shell {
            look,
            program,
            open: None,
            pointer: Pointer::default(),
            held: ModifiersState::empty(),
            size: None,
            error: None,
        };
        let end = self.0.run_app(&mut shell);
        shell.error.map_or(Ok(()), Err)?;
        end.map_err(|why| match why {
            // Nothing here ends with a number, so it is from winit, which has lost the connection.
            EventLoopError::ExitFailure(_) => Error::Gone,
            why => failed(why),
        })
    }
}

type Surface = softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>;

/// The window while it is there.
struct Open {
    surface: Surface,
    window: Rc<Window>,
    /// The last one, for when the window must be filled again without a change.
    picture: Picture,
    changed: bool,
    view: View,
}

struct Shell<'a, P> {
    look: Look<'a>,
    program: &'a mut P,
    open: Option<Open>,
    pointer: Pointer,
    held: ModifiersState,
    /// What the program was told last.
    size: Option<(u32, u32, u32)>,
    error: Option<Error>,
}

impl<P: Program> Shell<'_, P> {
    fn open(&mut self, desktop: &ActiveEventLoop) -> Result<(), Error> {
        // Nobody can know on which display it will open, so it must fit on each. A tenth is for bars of the desktop.
        let fits = desktop.available_monitors().filter_map(|monitor| {
            let size = monitor.size().to_logical::<u32>(monitor.scale_factor());
            (size.width > 0 && size.height > 0).then_some((size.width, size.height))
        });
        let wanted = (self.look.width, self.look.height);
        let (width, height) = fits.fold(wanted, |size, most| {
            let most = (most.0 * 9 / 10, most.1 * 9 / 10);
            if size.0 <= most.0 && size.1 <= most.1 {
                return size;
            }
            // Smaller, but of the same shape.
            View::new(size, most).size()
        });
        // The name is for rules of the desktop. On X11 it counts too.
        let attributes = Window::default_attributes()
            .with_title(self.look.title)
            .with_inner_size(LogicalSize::new(width, height))
            .with_name("maphos", "maphos");
        let window = Rc::new(desktop.create_window(attributes).map_err(failed)?);
        let context = softbuffer::Context::new(desktop.owned_display_handle()).map_err(failed)?;
        let surface = softbuffer::Surface::new(&context, window.clone()).map_err(failed)?;
        // A picture comes now anyway.
        if self.size(&window) == Next::Close {
            desktop.exit();
            return Ok(());
        }
        let picture = self.program.draw();
        let size = window.inner_size();
        window.request_redraw();
        self.open = Some(Open {
            view: View::new((picture.width, picture.height), size.into()),
            surface,
            window,
            picture,
            changed: false,
        });
        Ok(())
    }

    fn size(&mut self, window: &Window) -> Next {
        let (width, height) = window.inner_size().into();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Rust takes the nearest
        let scale = (window.scale_factor() * 100.0).round() as u32;
        let size = (width, height, scale);
        // Wayland tells it several times.
        if self.size.replace(size) == Some(size) {
            return Next::Wait;
        }
        self.program.event(Event::Size {
            width,
            height,
            scale,
        })
    }

    fn paint(&mut self) -> Result<(), Error> {
        let Some(open) = &mut self.open else {
            return Ok(());
        };
        let size = open.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        if core::mem::take(&mut open.changed) {
            open.picture = self.program.draw();
        }
        let picture = &open.picture;
        open.view = View::new((picture.width, picture.height), size.into());
        open.surface.resize(width, height).map_err(failed)?;
        let mut pixels = open.surface.buffer_mut().map_err(failed)?;
        open.view.paint(picture, &mut pixels);
        // So the next one waits until the desktop wants it.
        open.window.pre_present_notify();
        pixels.present().map_err(failed)
    }

    fn mouse(&mut self, desktop: &ActiveEventLoop, mouse: Mouse) {
        let Some(open) = &self.open else { return };
        if let Some(input) = self.pointer.step(&open.view, mouse) {
            self.tell(desktop, Event::Input(input));
        }
    }

    fn tell(&mut self, desktop: &ActiveEventLoop, event: Event) {
        let next = self.program.event(event);
        self.then(desktop, next);
    }

    fn then(&mut self, desktop: &ActiveEventLoop, next: Next) {
        match next {
            Next::Wait => {}
            Next::Draw => {
                if let Some(open) = &mut self.open {
                    open.changed = true;
                    open.window.request_redraw();
                }
            }
            Next::Close => desktop.exit(),
        }
    }

    fn check(&mut self, desktop: &ActiveEventLoop, result: Result<(), Error>) {
        if let Err(error) = result {
            self.error = Some(error);
            desktop.exit();
        }
    }
}

impl<P: Program> ApplicationHandler for Shell<'_, P> {
    fn resumed(&mut self, desktop: &ActiveEventLoop) {
        if self.open.is_none() {
            let result = self.open(desktop);
            self.check(desktop, result);
        }
    }

    fn user_event(&mut self, desktop: &ActiveEventLoop, (): ()) {
        self.tell(desktop, Event::Woken);
    }

    fn window_event(&mut self, desktop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.tell(desktop, Event::Close),
            WindowEvent::RedrawRequested => {
                let result = self.paint();
                self.check(desktop, result);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let Some(window) = self.open.as_ref().map(|open| open.window.clone()) else {
                    return;
                };
                let next = self.size(&window);
                self.then(desktop, next);
                window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (whole(position.x), whole(position.y));
                self.mouse(desktop, Mouse::Moved { x, y });
            }
            WindowEvent::CursorLeft { .. } => self.mouse(desktop, Mouse::Left),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.mouse(
                desktop,
                match state {
                    ElementState::Pressed => Mouse::Down,
                    ElementState::Released => Mouse::Up,
                },
            ),
            // winit counts upwards.
            WindowEvent::MouseWheel { delta, .. } => self.mouse(
                desktop,
                match delta {
                    MouseScrollDelta::LineDelta(_, y) => {
                        Mouse::Notches(whole(f64::from(y) * -1000.0))
                    }
                    MouseScrollDelta::PixelDelta(by) => Mouse::Pixels(whole(by.y * -1000.0)),
                },
            ),
            WindowEvent::ModifiersChanged(held) => self.held = held.state(),
            // `is_synthetic`: it was down before the window got the keyboard, so it is meant for another.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed() => {
                let press = Press {
                    key: match event.logical_key {
                        WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
                        WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
                        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
                        WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
                        _ => None,
                    },
                    text: event.text.as_deref(),
                    shift: self.held.shift_key(),
                    command: self.held.control_key()
                        || self.held.alt_key()
                        || self.held.super_key(),
                    again: event.repeat,
                };
                if is_power(event.logical_key == WinitKey::Named(NamedKey::F12), press) {
                    self.tell(desktop, Event::Power);
                } else if let Some(input) = key(press) {
                    self.tell(desktop, Event::Input(input));
                }
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.open = None;
    }
}

/// Down to the next whole number. What is too large becomes the largest.
#[allow(clippy::cast_possible_truncation)]
fn whole(n: f64) -> i32 {
    n.floor() as i32
}
