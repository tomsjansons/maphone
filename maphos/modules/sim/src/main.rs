//! `sim`, and the programs it starts. They are all in this one file, and the name it is started under says which, as their own
//! words on the command line stay as they are.
use scenario::Program;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let called = std::env::args().next().unwrap_or_default();
    let name = Path::new(&called).file_name();
    match name.and_then(|name| name.to_str()) {
        Some("world") => world::shell::main(),
        Some("phone") => phone::shell::main(),
        Some("test-screen") => sim::shell::closed(Program::Screen, test_screen::shell::main()),
        Some("controls") => sim::shell::closed(Program::Controls, controls::shell::main()),
        _ => sim::shell::main(),
    }
}
