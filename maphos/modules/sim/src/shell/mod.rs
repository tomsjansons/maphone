//! The terminal, files, and the programs.
//!
//! `sim --instance FOLDER WORDS...`, as `maphos/sim` calls it in the container. For `play` the folder is where it keeps what has failed.
mod live;
mod play;
mod process;
mod record;

use crate::{Request, can_be_seen, help, read};
use live::Live;
use scenario::{Line, Program};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::string::{String, ToString};
use std::vec::Vec;
use std::{env, eprintln, format, println};

/// Where the repository is in the container.
const TOP: &str = "/maphone";

/// Reads the command line, and does one thing.
pub fn main() -> ExitCode {
    let words = env::args_os().skip(1);
    let words: Vec<String> = words
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let (folder, words) = match words.as_slice() {
        [option, folder, words @ ..] if option == "--instance" => (absolute(folder), words),
        _ => {
            eprintln!(
                "sim --instance FOLDER WORDS...\nFrom the laptop: maphos/sim WORDS... [--name NAME]"
            );
            return ExitCode::from(2);
        }
    };
    let request = match read(words) {
        Ok(request) => request,
        Err(problem) => {
            eprintln!("sim: {problem}");
            return ExitCode::from(2);
        }
    };
    let result = match request {
        Request::Help => {
            println!("{}", help());
            Ok(())
        }
        Request::Play(files) => return play::play(&folder, &files),
        Request::Start(options) => Live::open(folder).and_then(|mut live| {
            live.start(&options)?;
            let (tree, stop) = (live.how("tree"), live.how("stop"));
            println!("world, phone, screen and controls run, and all is quiet. Look at it with {tree}");
            if !options.headless {
                println!(
                    "In the phone's window, F12 is the power button. Close it to end everything, or use {stop}"
                );
            }
            Ok(())
        }),
        Request::Stop if !folder.exists() => {
            println!("nothing was running");
            Ok(())
        }
        Request::Stop => Live::open(folder).and_then(|mut live| live.stop()),
        Request::Reset => Live::open(folder).and_then(|mut live| live.reset()),
        Request::Record(file) => Live::started(folder).and_then(|live| record::record(live, &file)),
        Request::StopRecording => {
            Live::started(folder).and_then(|mut live| record::stop(&mut live))
        }
        Request::Do(command) => Live::started(folder)
            .and_then(|mut live| live.run([Line::from(command)], &mut |said| println!("{said}"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("sim: {why}");
            ExitCode::FAILURE
        }
    }
}

/// A program with a window has ended, with this. If the window was closed, that is what somebody wanted, and no crash.
pub fn closed(program: Program, ended: ExitCode) -> ExitCode {
    if ended != ExitCode::SUCCESS {
        return ended;
    }
    let mut words = env::args_os().skip_while(|word| word != "--instance");
    let done = match words.nth(1) {
        Some(folder) => Live::open(absolute(&folder.to_string_lossy()))
            .and_then(|mut live| live.closed(program)),
        None => Ok(()),
    };
    match done {
        Ok(()) => ended,
        Err(why) => {
            eprintln!("{}: the window was closed, but {why}", program.word());
            ExitCode::FAILURE
        }
    }
}

/// A file as somebody named it, seen from where they are.
fn absolute(file: &str) -> PathBuf {
    env::current_dir().unwrap_or_else(|_| "/".into()).join(file)
}

/// A file as the laptop calls it. `maphos/sim` says where the repository is there.
fn outside(path: &Path) -> String {
    let top = env::var("MAPHOS_ROOT").ok();
    let inside = path.strip_prefix(TOP).ok();
    match (top, inside) {
        (Some(top), Some(inside)) => Path::new(&top).join(inside),
        _ => path.into(),
    }
    .display()
    .to_string()
}

/// What to say when a file can't be read. In the container most of them can't be seen, and "No such file" alone would be wrong.
fn unreadable(path: &Path, why: &str) -> String {
    let hint = match env::var("MAPHOS_ROOT") {
        Ok(root) if !can_be_seen(&path.to_string_lossy()) => {
            format!(". Only files in {root}/maphos/ and {root}/build/maphos/ can be seen from here")
        }
        _ => String::new(),
    };
    format!("can't read {}: {why}{hint}", outside(path))
}

/// What to say when a file can't be written. In the container most of them can't.
fn unwritable(path: &Path, why: &str) -> String {
    let hint = if path.starts_with(TOP) && !path.starts_with(Path::new(TOP).join("build/maphos")) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let there = outside(&Path::new(TOP).join("build/maphos").join(&*name));
        format!(". Only files in build/maphos/ can be written, such as {there}")
    } else {
        String::new()
    };
    format!("can't write {}: {why}{hint}", outside(path))
}
