//! The program. Everything is in `shell.rs`, so that tests of other crates can run it too.
fn main() -> std::process::ExitCode {
    test_screen::shell::main()
}
