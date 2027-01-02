//! Scenario files, each with a new phone of its own, several at the same time.
use super::live::Live;
use super::{absolute, outside};
use crate::{Options, unique_names};
use scenario::{Window, read};
use sim_api::{ScreenCommand, ScreenDone};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::string::{String, ToString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::vec::Vec;
use std::{env, format, fs, println, thread};

/// Each has four programs, and the laptop has other things to do too.
const AT_ONCE: usize = 4;

/// `kept` is the folder for what has failed, and for pictures.
pub fn play(kept: &Path, files: &[String]) -> ExitCode {
    let names = unique_names(files);
    let (next, failed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let work = || {
        while let Some((file, name)) = {
            let n = next.fetch_add(1, Ordering::Relaxed);
            files.get(n).zip(names.get(n))
        } {
            let result = one(&absolute(file), &kept.join(name));
            let file = outside(Path::new(file));
            match result {
                Ok(said) => println!("ok      {file}{said}"),
                Err(why) => {
                    failed.fetch_add(1, Ordering::Relaxed);
                    println!("FAILED  {file}\n  {}", why.replace('\n', "\n  "));
                }
            }
        }
    };
    let workers = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..workers.min(AT_ONCE).min(files.len()) {
            scope.spawn(work);
        }
    });
    let failed = failed.into_inner();
    println!("{} passed, {failed} failed", files.len() - failed);
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// A phone that is gone when this is dropped, whatever happens.
struct Fresh(Live);

impl Fresh {
    fn new(pictures: &Path) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("maphos-play-{}-{n}", std::process::id()));
        // Left by a process that had the same number.
        let _ = fs::remove_dir_all(&folder);
        Live::for_scenario(folder, pictures.into()).map(Self)
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = self.0.end();
        let _ = fs::remove_dir_all(self.0.instance.folder());
    }
}

/// Plays one. What comes back is to be printed.
fn one(file: &Path, kept: &Path) -> Result<String, String> {
    let text =
        fs::read_to_string(file).map_err(|why| format!("can't read {}: {why}", outside(file)))?;
    let lines = read(&text).map_err(|problems| {
        let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
        problems.join("\n")
    })?;
    // What was kept of it the last time isn't true any more.
    let _ = fs::remove_dir_all(kept);
    let mut fresh = Fresh::new(kept)?;
    let options = Options {
        headless: true,
        ..Options::default()
    };
    let result = fresh.0.start(&options);
    let result = result.and_then(|()| fresh.0.run(lines, &mut |_| ()));
    match result {
        Ok(()) if kept.exists() => Ok(format!(", pictures in {}", outside(kept))),
        Ok(()) => Ok(String::new()),
        Err(why) => {
            let what = keep(&mut fresh.0, kept);
            Err(format!("{why}\n{what}"))
        }
    }
}

/// Keeps how everything is at this moment. What a program that is gone would have to tell is left out.
fn keep(live: &mut Live, kept: &Path) -> String {
    let mut names: Vec<&str> = Vec::new();
    let mut write = |name: &'static str, text: String| {
        let written = fs::create_dir_all(kept).and_then(|()| fs::write(kept.join(name), text));
        if written.is_ok() {
            names.push(name);
        }
    };
    write("log.txt", live.log());
    if let Ok(Ok(ScreenDone::Tree(tree))) =
        live.screen(Window::Phone, ScreenCommand::Tree { style: true })
    {
        write("tree.txt", format!("{tree}\n"));
        if let Ok(json) = serde_json::to_string_pretty(&tree) {
            write("tree.json", json);
        }
    }
    let file = PathBuf::from("screen.png").display().to_string();
    if let Ok(Ok(_)) = live.screen(Window::Phone, ScreenCommand::Screenshot { file }) {
        names.push("screen.png");
    }
    format!("kept in {}: {}", outside(kept), names.join(", "))
}
