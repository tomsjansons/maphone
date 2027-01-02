//! Without a display there is an error that says so, and no panic.
use std::{env, process::Command};
use window::{Desktop, Error};

fn main() {
    if env::args().nth(1).as_deref() != Some("here") {
        // Again, as whoever runs this may have a display. One that is named but not there is no better than none.
        for display in [None, Some("/nowhere/wayland-9")] {
            let mut again = Command::new(env::current_exe().unwrap());
            again
                .arg("here")
                .envs(display.map(|d| ("WAYLAND_DISPLAY", d)));
            for name in ["DISPLAY", "WAYLAND_SOCKET", "WAYLAND_DISPLAY"] {
                if name != "WAYLAND_DISPLAY" || display.is_none() {
                    again.env_remove(name);
                }
            }
            assert!(again.status().unwrap().success(), "with {display:?}");
        }
        return;
    }
    let error = Desktop::open().expect_err("there is no display");
    println!("{error}");
    assert!(matches!(error, Error::NoDisplay(_)));
}
