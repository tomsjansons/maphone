//! The logs of all programs as one.
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use wire::{LogLine, decode};

/// How many letters of a line are shown where only its end matters.
const LONGEST: usize = 400;

/// The lines of these files in the order in which they were written. Each begins with the made-up time in seconds, if its program
/// knows it. What can't be read is shown as it is, behind what came before it.
pub fn log<'a>(files: impl IntoIterator<Item = &'a str>) -> String {
    let mut lines: Vec<(u64, String)> = Vec::new();
    for file in files {
        let mut last = 0;
        for line in file.lines() {
            lines.push(match decode::<LogLine>(line.as_bytes()) {
                Ok(read) => {
                    last = read.real_ms;
                    (last, shown(&read))
                }
                Err(_) => (last, line.to_string()),
            });
        }
    }
    // Those of the same moment stay as they came.
    lines.sort_by_key(|(at, _)| *at);
    let mut text = String::new();
    for (_, line) in lines {
        text.push_str(&line);
        text.push('\n');
    }
    text
}

fn shown(line: &LogLine) -> String {
    let at = line
        .at
        .map_or_else(String::new, |at| format!("{}.{:03}", at / 1000, at % 1000));
    format!(
        "{at:>10} {:<11} {} {}",
        line.program, line.event, line.detail
    )
}

/// The last lines of a text, each cut if it is long, and with two blanks in front.
pub fn last_lines(text: &str, most: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let last = lines.get(lines.len().saturating_sub(most)..).unwrap_or(&[]);
    let mut text = String::new();
    for line in last {
        text.push_str("\n  ");
        text.extend(line.chars().take(LONGEST));
        if line.chars().nth(LONGEST).is_some() {
            text.push_str(" ...");
        }
    }
    text
}
