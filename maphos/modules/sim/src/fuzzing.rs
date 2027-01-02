//! What must hold for any words, and for any log.
use crate::{Request, last_lines, log, read, unique_names};
use alloc::borrow::ToOwned;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use scenario::Command;
use wire::chance::Bytes;

const WORDS: [&str; 24] = [
    "start",
    "--headless",
    "--size",
    "modern",
    "540x1132@150",
    "--theme",
    "dark",
    "--clock",
    "real",
    "stop",
    "reset",
    "play",
    "a.scenario",
    "b/a.scenario",
    "record",
    "--stop",
    "help",
    "battery",
    "3",
    "restart",
    "phone",
    "tap",
    "Answer",
    "stpo",
];

/// Words are understood or say why not, and words of a scenario mean the same as in one. No line of a log is lost.
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    let mut words: Vec<String> = Vec::new();
    for _ in 0..bytes.below(6) {
        words.push(match bytes.below(8) {
            0 => some_text(&mut bytes),
            _ => bytes.pick(&WORDS).map_or("", |word| word).to_owned(),
        });
    }
    match read(&words) {
        Ok(Request::Do(command)) => assert_eq!(Command::from_shell(&words), Ok(command)),
        Ok(Request::Play(files)) => {
            let names = unique_names(&files);
            assert_eq!(names.len(), files.len());
            assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), files.len());
            let plain = |c: char| c.is_alphanumeric() || "-_.".contains(c);
            assert!(
                names
                    .iter()
                    .all(|name| name.chars().all(plain) && !name.starts_with('.'))
            );
        }
        Ok(_) => {}
        Err(problem) => assert!(!problem.wrong.is_empty() && !problem.possible.is_empty()),
    }

    let mut files = Vec::new();
    for _ in 0..bytes.below(4) {
        let mut file = String::new();
        for _ in 0..bytes.below(8) {
            file.push_str(&match bytes.below(4) {
                0 => some_text(&mut bytes),
                _ => alloc::format!(
                    r#"{{"real_ms":{},"at":{},"program":"phone","event":"event","detail":null}}"#,
                    bytes.byte(),
                    bytes.byte()
                ),
            });
            file.push('\n');
        }
        files.push(file);
    }
    let all = log(files.iter().map(String::as_str));
    let count = |text: &str| text.lines().count();
    assert_eq!(
        count(&all),
        files.iter().map(|file| count(file)).sum::<usize>()
    );
    let most = usize::from(bytes.below(20));
    assert_eq!(
        count(last_lines(&all, most).trim_start_matches('\n')),
        most.min(count(&all))
    );
}

fn some_text(bytes: &mut Bytes<'_>) -> String {
    let n = bytes.below(12).into();
    String::from_utf8_lossy(bytes.take(n)).into_owned()
}
