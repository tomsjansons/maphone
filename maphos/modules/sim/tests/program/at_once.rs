//! Several commands at the same moment, on one phone.
use super::*;

/// Each changes the list of programs, and none may lose what the other has written.
#[test]
fn two_programs_are_restarted_at_once() {
    let phone = Phone::start();
    for _ in 0..3 {
        let restart = |program: &str| {
            let mut command = sim(&phone.0);
            command.args(["restart", program]);
            command.stdout(Stdio::null()).stderr(Stdio::piped());
            command.spawn().unwrap()
        };
        let both = ["phone", "screen", "controls"].map(restart);
        for one in both {
            assert_eq!(said(one.wait_with_output().unwrap()), Ok(String::new()));
        }
        // None twice, and each on the list, or it would not be told to end or be seen as missing.
        assert_eq!(phone.processes().len(), 4);
        for program in ["world", "phone", "test-screen", "controls"] {
            let pid = phone.pid(program);
            let words = fs::read_to_string(format!("/proc/{pid}/cmdline")).unwrap();
            assert!(words.starts_with(program), "{words}");
        }
    }
    phone.does("call from mum");
    phone.does("expect \"Mum\"");
}

/// Commands that change nothing in the list go on next to one that does.
#[test]
fn a_command_waits_for_a_program_that_is_being_restarted() {
    let phone = Phone::start();
    let mut restart = sim(&phone.0)
        .args(["restart", "phone"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    while restart.try_wait().unwrap().is_none() {
        phone.does("battery 33");
    }
    assert!(restart.wait().unwrap().success());
    phone.does("expect \"33 %\"");
}

#[test]
fn only_one_records() {
    let phone = Phone::start();
    let record = |file: &str| {
        let mut command = sim(&phone.0);
        command.args(["record", file]).current_dir(&phone.0);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    };
    let mut both = ["a.scenario", "b.scenario"].map(record);
    // The one that is refused ends by itself, and the other goes on.
    let refused = loop {
        if let Some(n) = both
            .iter_mut()
            .position(|one| one.try_wait().unwrap().is_some())
        {
            break n;
        }
        std::thread::yield_now();
    };
    let [a, b] = both;
    let (refused, other, file, left) = if refused == 0 {
        (a, b, "b.scenario", "a.scenario")
    } else {
        (b, a, "a.scenario", "b.scenario")
    };
    let (_, why) = said(refused.wait_with_output().unwrap()).unwrap_err();
    assert!(why.contains("somebody records here already"), "{why}");
    assert!(!phone.0.join(left).exists());
    phone.does("battery 33");
    phone.does("record --stop");
    assert!(said(other.wait_with_output().unwrap()).is_ok());
    let recorded = fs::read_to_string(phone.0.join(file)).unwrap();
    assert!(recorded.ends_with("battery 33\n"), "{recorded}");
}
