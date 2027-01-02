//! Runs the real program on the examples. `maphos/check` builds an engine for them and names it in
//! `MAPHOS_FUZZ_EXAMPLES`.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    thread,
};

/// A folder for finds of one test alone.
fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("fuzz-test-{}-{test}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn fuzz(folder: &PathBuf, words: &[&str]) -> (bool, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_fuzz"))
        .args(words)
        .env("MAPHOS_FUZZ_DIR", folder)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&[stdout, stderr].concat()).into_owned();
    println!("fuzz {words:?}: {status}\n{text}");
    (status.success(), text)
}

/// The file from the printed command, which must repeat the fault.
fn repeat_as_told(folder: &PathBuf, told: &str) -> Vec<u8> {
    let (_, command) = told.split_once("maphos/check fuzz ").unwrap();
    let words: Vec<&str> = command.split_whitespace().collect();
    let (good, text) = fuzz(folder, &words);
    assert!(!good && text.contains("FAILED"));
    fs::read(words[2]).unwrap()
}

#[test]
fn finds_a_planted_bug_and_always_the_same_way() {
    let round = |name: &str| {
        let folder = folder(name);
        let (good, text) = fuzz(&folder, &["short", "example-bug"]);
        assert!(!good && text.contains("the door is open"));
        let files = fs::read_dir(folder.join("finds/example-bug")).unwrap();
        let mut files: Vec<_> = files.map(|entry| entry.unwrap().file_name()).collect();
        files.sort();
        (folder, text, files)
    };
    // No chance hits four bytes in a row, so this shows that it sees which code runs. And there is
    // nothing smaller that fails.
    let (one, other) = thread::scope(|scope| {
        let other = scope.spawn(|| round("bug-2"));
        (round("bug-1"), other.join().unwrap())
    });
    let (folder, text, files) = one;
    assert_eq!(repeat_as_told(&folder, &text), b"Open");
    // Finds are named after their content. It took many thousand inputs to get to this one.
    assert_eq!(files, other.2);
}

#[test]
fn finds_16_bit_numbers() {
    let folder = folder("numbers");
    let (good, text) = fuzz(&folder, &["short", "example-numbers"]);
    assert!(!good && text.contains("the two numbers"));
    let input = repeat_as_told(&folder, &text);
    assert_eq!(input, [0xEF, 0xBE, 0x34, 0x12]);
}

#[test]
fn keeps_the_input_that_used_up_the_stack() {
    let folder = folder("overflow");
    let (good, text) = fuzz(&folder, &["short", "example-overflow"]);
    assert!(!good && text.contains("signal 11"));
    assert_eq!(repeat_as_told(&folder, &text), b"!");
}

#[test]
fn stops_what_never_ends() {
    let folder = folder("endless");
    let (good, text) = fuzz(&folder, &["short", "example-endless"]);
    assert!(!good && text.contains("timeout"));
    assert!(text.contains("maphos/check fuzz repeat example-endless"));
}

#[test]
fn leaves_good_code_alone() {
    let folder = folder("good");
    let (good, text) = fuzz(&folder, &["short", "example-good"]);
    assert!(good && text.contains("50000 inputs"));
    assert!(!folder.join("finds").exists());
}

#[test]
fn of_several_at_once_each_is_heard() {
    let folder = folder("several");
    let names = ["example-endless", "example-good", "example-overflow"];
    let (good, text) = fuzz(&folder, &["short", names[0], names[1], names[2]]);
    // One that finds something doesn't stop the others.
    assert!(!good && text.contains("example-good: 50000 inputs"));
    assert!(text.contains("signal 11") && text.contains("timeout"));
    // And what each says isn't mixed.
    for name in [names[0], names[2]] {
        let (_, said) = text
            .split_once(&format!("{name}: FOUND SOMETHING"))
            .unwrap();
        let (_, command) = said.split_once("maphos/check fuzz repeat ").unwrap();
        assert!(command.starts_with(name), "{text}");
    }
}

#[test]
fn a_long_round_keeps_what_it_learned() {
    let folder = folder("long");
    let (good, _) = fuzz(&folder, &["long", "example-good", "1"]);
    assert!(good);
    let corpus = fs::read_dir(folder.join("corpus/example-good")).unwrap();
    assert!(corpus.count() > 1);
}

#[test]
fn says_what_is_wrong_with_the_words() {
    let folder = folder("words");
    for (words, answer) in [
        (
            &["short", "nobody"][..],
            "there is no target nobody. There are",
        ),
        (&["long", "example-good", "soon"], "no number of seconds"),
        (&["long", "0"], "does nothing"),
        (&["repeat", "example-good", "/no/file"], "/no/file"),
        (&[], "usage"),
    ] {
        let (good, text) = fuzz(&folder, words);
        assert!(!good && text.contains(answer));
    }
}
