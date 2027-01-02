//! What is printed.
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use scenario::{Act, Command, Done, Told};
use sim_api::{ScreenDone, Tree};

/// What a single command has done. A tree that was asked for as JSON is nothing but JSON, so that a program can read it.
pub fn json_or_text(told: &Told) -> String {
    match (&told.line.command, &told.done) {
        (Command::Screen(_, Act::Tree { style, json }), Done::Screen(ScreenDone::Tree(tree))) => {
            if *style || *json {
                json_of(tree)
            } else {
                tree.to_string()
            }
        }
        _ => told.to_string(),
    }
}

fn json_of(tree: &Tree) -> String {
    serde_json::to_string_pretty(tree).unwrap_or_else(|why| format!("{{\"error\": \"{why}\"}}"))
}

/// Whether `maphos/sim` lets a file with this whole path be seen in the container. `..` is taken as it is written.
pub fn can_be_seen(path: &str) -> bool {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    matches!(
        parts[..],
        ["maphone", "maphos", ..] | ["maphone", "build", "maphos", ..]
    )
}

/// A name for what is kept of each file: that of the file without its folder and ending. No two are the same, and each can be a
/// folder.
pub fn unique_names(files: &[String]) -> Vec<String> {
    let mut taken = BTreeSet::new();
    let mut names = Vec::new();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or("");
        let name = name.split_once('.').map_or(name, |(name, _)| name);
        let plain = |c: char| {
            if c.is_alphanumeric() || "-_".contains(c) {
                c
            } else {
                '_'
            }
        };
        let name: String = name.chars().take(60).map(plain).collect();
        let name = if name.is_empty() {
            "scenario".into()
        } else {
            name
        };
        let mut one = name.clone();
        let mut n = 2;
        while !taken.insert(one.clone()) {
            one = format!("{name}.{n}");
            n += 1;
        }
        names.push(one);
    }
    names
}
