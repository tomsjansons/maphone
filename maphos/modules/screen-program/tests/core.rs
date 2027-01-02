//! The command line, and the fuzz target with seeded bytes. The rest is tested with a real app, in `test-screen`.
use screen_program::Options;
use ui::{Screen, Theme};

fn read(words: &str) -> Result<Options, String> {
    let words: Vec<String> = words.split_whitespace().map(Into::into).collect();
    Options::read(&words)
}

#[test]
fn sizes_and_themes() {
    let plain = read("--instance a").unwrap();
    assert_eq!((plain.instance.as_str(), plain.screen), ("a", Screen::A30));
    for (words, screen) in [
        ("--size a30", Screen::A30),
        ("--size 540x1132", Screen::A30),
        ("--size modern --theme light", Screen::MODERN),
        ("--size 1080x2400@300", Screen::MODERN),
        ("--theme dark", Screen::A30.theme(Theme::DARK)),
    ] {
        let words = format!("{words} --instance a");
        assert_eq!(read(&words).unwrap().screen, screen, "{words}");
    }
}

#[test]
fn what_is_wrong_is_named() {
    for (words, why) in [
        ("", "--instance is missing"),
        ("--instance", "--instance needs a value"),
        ("--instance a --big 1", "--big is not an option"),
        ("--instance a --theme blue", "not blue"),
        ("--instance a --size 0x5", "not 0x5"),
        ("--instance a --size 5x5@7", "not 5x5@7"),
        ("--instance a --size 9000x5", "not 9000x5"),
    ] {
        let said = read(words).unwrap_err();
        assert!(said.contains(why), "{words}: {said}");
    }
}

#[test]
fn fuzz_some() {
    wire::chance::seeded(150, 300, screen_program::fuzz);
}
