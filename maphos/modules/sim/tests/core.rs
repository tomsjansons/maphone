//! What can be told without starting anything.
use scenario::{GUIDE, Program};
use sim::{
    List, Options, Process, Request, Stat, can_be_seen, has_noticed, help, last_lines, log, read,
    unique_names,
};
use wire::{Counts, LinkCounts};

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(String::from).collect()
}

fn wrong(line: &str) -> String {
    read(&words(line)).unwrap_err().to_string()
}

#[test]
fn wrong_words_say_what_is_possible() {
    for (line, says) in [
        (
            "batery 3",
            "\"batery\" is no command. Did you mean battery?",
        ),
        ("strt", "Did you mean start?"),
        (
            "battery 101",
            "101 is no number from 0 to 100\n  possible: battery 0..100",
        ),
        ("start --size big", "a size is a30, modern or for example"),
        (
            "start --clock",
            "--clock needs a value\n  possible: start [--headless]",
        ),
        (
            "start --clock fast",
            "the clock is manual or real, not fast",
        ),
        ("start --utc-offset 900", "at most 14 hours"),
        ("start --theme blue", "the theme is light or dark, not blue"),
        ("start --headles", "--headles is not an option"),
        ("stop now", "now is too much"),
        ("play", "the files are missing"),
        ("play --all", "no file can be called \"--all\""),
        (
            "record",
            "the name of the file is missing\n  possible: record FILE, or record --stop",
        ),
        (
            "kill everything",
            "everything is no program\n  possible: world, phone, screen, controls",
        ),
    ] {
        let said = wrong(line);
        assert!(said.contains(says), "{line}: {said}");
    }
}

#[test]
fn help_has_everything() {
    assert_eq!(read(&[]), Ok(Request::Help));
    let help = help();
    for usage in GUIDE {
        assert!(help.contains(usage.how) && help.contains(usage.example));
    }
}

#[test]
fn a_whole_line_can_be_one_word() {
    let line = vec!["expect \"Answer\" height >= 48".to_string()];
    assert!(matches!(read(&line), Ok(Request::Do(_))));
}

#[test]
fn options_become_words_of_the_programs() {
    let Ok(Request::Start(options)) = read(&words("start --headless --size modern --theme dark"))
    else {
        panic!();
    };
    assert_eq!(
        options.words(Program::Screen),
        words("--size modern --theme dark")
    );
    assert_eq!(options.words(Program::World), words("--clock manual"));
    assert!(options.words(Program::Phone).is_empty());
    // Somebody who looks at a window wants to see the time pass.
    assert_eq!(
        Options::default().words(Program::World),
        words("--clock real")
    );
    assert_eq!(options.words(Program::Controls), words("--theme dark"));
    let Ok(Request::Start(options)) = read(&words("start --size modern --utc-offset -210")) else {
        panic!();
    };
    let both = [Program::Screen, Program::Controls].map(|program| options.words(program));
    assert_eq!(both, [words("--size modern --window"), words("--window")]);
    let real = words("--clock real --utc-offset -210");
    assert_eq!(options.words(Program::World), real);
    // The made-up clock begins at the same time everywhere.
    let Ok(Request::Start(options)) = read(&words("start --headless --utc-offset 60")) else {
        panic!();
    };
    assert_eq!(options.words(Program::World), words("--clock manual"));
}

#[test]
fn what_the_kernel_says_of_a_process() {
    let line = |name: &str, state: &str, threads: u32| {
        format!(
            "12 ({name}) {state} 1 12 12 0 -1 4194560 1 0 0 0 1 2 0 0 20 0 {threads} 0 98765 1 2 3"
        )
    };
    let stat = |line: String| Stat::read(&line);
    let (began, alive) = (98765, true);
    assert_eq!(stat(line("phone", "S", 5)), Some(Stat { began, alive }));
    assert_eq!(stat(line("a) Z (b", "R", 1)), Some(Stat { began, alive }));
    // Threads that are still ending hold the sockets.
    assert_eq!(stat(line("phone", "Z", 2)), Some(Stat { began, alive }));
    let alive = false;
    assert_eq!(stat(line("phone", "Z", 1)), Some(Stat { began, alive }));
    assert_eq!(stat("12 (phone) S 1".into()), None);
    assert_eq!(stat(String::new()), None);
}

#[test]
fn who_has_noticed_that_a_program_is_gone() {
    let some = |program: &str, with: &[&str]| Counts {
        program: program.into(),
        links: with
            .iter()
            .map(|with| LinkCounts {
                link: format!("{program} {with}"),
                with: (*with).into(),
                sent: 0,
                handled: 0,
            })
            .collect(),
        missing: vec![],
    };
    let counts = |program: &str, with: &[&str]| Some(some(program, with));
    // The phone calls the world `device`, and the screen is called by its own name.
    let phone = || counts("phone", &["device", "test-screen"]);
    assert!(!has_noticed(Program::World, &[phone()]));
    assert!(!has_noticed(Program::Screen, &[phone()]));
    assert!(has_noticed(Program::Phone, &[phone()]));
    assert!(has_noticed(
        Program::World,
        &[counts("phone", &["test-screen"])]
    ));
    assert!(has_noticed(Program::World, &[]));
    // Who runs and doesn't say may still believe that it is there.
    assert!(!has_noticed(Program::Phone, &[phone(), None]));
}

#[test]
fn the_list_keeps_its_order() {
    let mut list = List::default();
    let process = |pid| Process { pid, began: 1 };
    list.set(Program::Screen, Some(process(3)));
    list.set(Program::World, Some(process(1)));
    list.set(Program::Phone, Some(process(2)));
    list.set(Program::Phone, None);
    let (world, screen) = ((Program::World, process(1)), (Program::Screen, process(3)));
    assert_eq!(list.programs(), [world, screen]);
}

#[test]
fn logs_become_one() {
    let line = |at: u64, real: u64, program: &str| {
        format!(
            r#"{{"real_ms":{real},"at":{at},"program":"{program}","event":"did","detail":{{"n":1}}}}"#
        )
    };
    let world = format!(
        "{}\nbroken\n{}\n",
        line(0, 5, "world"),
        line(12_034, 9, "world")
    );
    let phone = format!("{}\n", line(1, 7, "phone"));
    assert_eq!(
        log([world.as_str(), phone.as_str()]),
        "     0.000 world       did {\"n\":1}\nbroken\n     0.001 phone       did {\"n\":1}\n    12.034 world       did {\"n\":1}\n"
    );
    assert_eq!(last_lines("a\nb\nc\n", 2), "\n  b\n  c");
    assert_eq!(last_lines("", 2), "");
    assert!(last_lines(&"x".repeat(500), 1).ends_with("x ..."));
}

#[test]
fn what_can_be_seen_in_the_container() {
    for path in [
        "/maphone/maphos/scenarios/a.scenario",
        "/maphone/build/maphos/a",
        "/maphone/x/../maphos/./a",
    ] {
        assert!(can_be_seen(path), "{path}");
    }
    for path in [
        "/maphone/a.scenario",
        "/maphone/maphos/../a.scenario",
        "/maphone/build/a",
        "/maphone/maphosa/b",
        "/tmp/maphone/maphos/a",
        "/../a",
        "",
    ] {
        assert!(!can_be_seen(path), "{path}");
    }
}

#[test]
fn names_for_what_is_kept() {
    let files = [
        "a/mum.scenario",
        "b/mum.scenario",
        "my file.x.y",
        "..",
        "mum",
    ]
    .map(String::from);
    assert_eq!(
        unique_names(&files),
        ["mum", "mum.2", "my_file", "scenario", "mum.3"]
    );
}
