//! The programs `world`, `phone` and `test-screen` in one, for the tests in here. The name it is started under says which,
//! as their own words on the command line stay as they are. See README.md.
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let called = std::env::args().next().unwrap_or_default();
    let name = Path::new(&called).file_name();
    match name.and_then(|name| name.to_str()) {
        Some("world") => world::shell::main(),
        Some("phone") => phone::shell::main(),
        Some("test-screen") => test_screen::shell::main(),
        _ => {
            eprintln!("this is only for the tests in screen-world");
            ExitCode::from(2)
        }
    }
}
