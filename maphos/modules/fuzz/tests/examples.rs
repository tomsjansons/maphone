//! Runs the real program on the examples. `maphos/check` builds the engine and names it in
//! `MAPHOS_FUZZ_ENGINE`.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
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
    // No chance hits six bytes in a row, so this shows that it sees which code runs. And there is
    // nothing smaller that fails.
    let (folder, text, files) = round("bug-1");
    assert_eq!(repeat_as_told(&folder, &text), b"OpenIt");
    // Finds are named after their content. It took many thousand inputs to get to this one.
    assert_eq!(files, round("bug-2").2);
}

#[test]
fn finds_16_bit_numbers() {
    let folder = folder("numbers");
    let (good, text) = fuzz(&folder, &["short", "example-numbers"]);
    assert!(!good && text.contains("the three numbers"));
    let input = repeat_as_told(&folder, &text);
    assert_eq!(input, [0xEF, 0xBE, 0x34, 0x12, 0x5A, 0xA5]);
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
