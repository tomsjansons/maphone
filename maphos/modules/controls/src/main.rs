//! The program. Everything is in `shell.rs`, so that `sim` can be it too.
fn main() -> std::process::ExitCode {
    controls::shell::main()
}
