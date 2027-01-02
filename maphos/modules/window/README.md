# window

A window on the laptop: shows a picture that `ui` drew, and hands over mouse and keys in the types that `ui` takes. For
`test-screen` and `controls`.

```rust
let desktop = Desktop::open()?;            // on the main thread. Fails with a clear error if there is no display
let waker = desktop.waker();               // for other threads
hub.on_event(move || waker.wake());        // the hub of `wire`, which reads the sockets
desktop.show(Look { title: "Phone", width: 540, height: 1132 }, &mut program)?; // comes back when it is closed

impl Program for Phone {
    fn event(&mut self, event: Event) -> Next {
        match event {
            Event::Input(input) => { let action = self.ui.input(&mut self.frame, input); /* ... */ Next::Draw }
            Event::Woken => { while let Some(event) = self.hub.next(Some(Duration::ZERO)) { /* ... */ } Next::Draw }
            Event::Size { .. } => Next::Wait,  // the controls lay out for the new size, and answer Draw
            Event::Power => { /* the power button */ Next::Draw }
            Event::Close => Next::Close,
        }
    }
    fn draw(&mut self) -> Picture { self.ui.draw(&self.frame) }
}
```

`cargo run -p window --example page` is such a program. It needs the socket of the desktop, as `maphos/sim start` passes it.

## Handles
- **Drawing only after a change.** Many `Next::Draw` in a row give one call of `draw`. When only the window
  has to be filled again, the last picture is used. A window that nobody sees is drawn about once a second or not at all.
- **Size:** the picture is shown pixel by pixel in the middle, or each pixel as 2x2, 3x3 and so on if there is room.
  So it is always sharp, and a display with 200 % shows it twice as large. Only if it doesn't fit, it is shrunk until all of it can be seen.
- **A phone higher than the display:** the window starts at most 9/10 as high as the lowest display. So a phone with 2400
  pixels is shrunk on the laptop. Make the window larger to see it sharp.
- **The mouse is a finger.** It counts only with the left button down, and starts only on the picture. Leaving the window gives `Cancel`.
  Places are always pixels of the picture, outside of it below 0 or above its size.
- **Wheel and touchpad.** A notch is 1/16 of the picture's height.
- **Keys:** text in the laptop's layout, with AltGr and dead keys, and those in `ui::Key`. With Ctrl, Alt or the
  desktop's key held, nothing comes. A held Enter or Escape counts once.
- **F12 is the power button** of the phone. It gives no text, sits in a corner like a real one, and desktops leave it alone.
- **Wayland or X11**, by what is named: `WAYLAND_DISPLAY`, or else `DISPLAY`. If a Wayland is named but doesn't answer, X11 isn't tried.

## Does not handle
- What is drawn, and what a tap means: `ui`.
- Sockets and the phone: the programs.
- Whether a window is wanted at all: the programs. Without one, don't call `Desktop::open`, and nothing here is used.
- Passing the desktop's socket into the container: `maphos/sim`.
- Two windows in one program, touchscreens, scrolling sideways, the clipboard, input methods as for Chinese.

## Good to know
- `Desktop::open` panics on any other thread than the main one. A process has one try: a second one is `Error::Again`, also if
  the first failed or its window is closed. That is how winit is.
- **When the desktop ends**, `show` comes back with `Error::Gone` on Wayland. On X11 it doesn't come back: Xlib writes a line of its own and ends the
  whole process with 1, and nobody here is asked.
- **Dead keys and Compose** come from a table that `LC_CTYPE` names. `maphos/sim` sets it, as the table for no language has no Latvian letters.
- The size in `Look` is for 100 %. With 150 % the window is half as large again, but the phone stays at its own pixels with something free around it.
- Desktops that leave title bars to programs, such as niri in its default and GNOME, get a plain one from winit, without words.
- **Shrinking takes time:** on the laptop in a debug build about 25 ms for a picture of 1080x2400, and less without: 4. That comes on top of what
  `ui` needs. It is this fast only because most rows of a screen look like the one above.
- Rules of the desktop can find the windows by the name (app-id) `maphos`.

## Core and shell
The core is `View`, which says where the picture lies, fills the window and turns places back, and `Pointer` and `key`. The shell
is `src/shell.rs`, behind the feature `std`.

The fuzz target paints pictures into windows of any size, and checks that what is seen at a place is what the
pointer finds there. `tests/no_display.rs` checks the error. Mouse and keys of a real desktop need a person.

## Libraries
winit and softbuffer open the libraries of Wayland and X11 while the program runs. They are in the `Containerfile`. With musl that needs
a program that is linked dynamically, which is what Alpine's Rust makes.

Licences of what they bring along: MIT or a choice with it, except Apache-2.0 for `winit` and `gethostname`, and ISC for
`libloading`. All fit GPL-3.0. They want their text to be passed on.
