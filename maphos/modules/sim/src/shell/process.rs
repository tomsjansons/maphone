//! Starting and ending the programs. Each `sim` is a process of its own, so nobody here is their parent for long.
use crate::{List, Options, Process, Stat, name};
use scenario::Program;
use std::fs::{self, File};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{format, io, thread};
use wire::shell::Instance;

/// Between two looks at something that is about to happen.
pub const SOON: Duration = Duration::from_micros(200);

/// What the kernel says about a process with this number.
fn stat(pid: u32) -> Option<Stat> {
    Stat::read(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// This program itself.
pub fn me() -> io::Result<Process> {
    let pid = std::process::id();
    let began = stat(pid)
        .ok_or_else(|| io::Error::other("/proc can't be read"))?
        .began;
    Ok(Process { pid, began })
}

/// Whether it still runs.
pub fn alive(process: Process) -> bool {
    stat(process.pid).is_some_and(|stat| stat.alive && stat.began == process.began)
}

/// What the program prints, such as why it can't start, or where it panicked.
pub fn printed(instance: &Instance, program: Program) -> std::path::PathBuf {
    instance.log(name(program)).with_extension("txt")
}

/// Starts a program. It goes on when this one ends, and holds neither the terminal nor the folder.
pub fn spawn(instance: &Instance, program: Program, options: &Options) -> io::Result<Process> {
    let prints = File::options()
        .create(true)
        .append(true)
        .open(printed(instance, program))?;
    // Our own file, also when a newer one has been built in its place.
    let child = Command::new("/proc/self/exe")
        .arg0(name(program))
        .arg("--instance")
        .arg(instance.folder())
        .args(options.words(program))
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(prints.try_clone()?)
        .stderr(prints)
        .process_group(0)
        .spawn()?;
    let pid = child.id();
    // Nobody has asked how it ended, so it is there even if it has ended already.
    let began = stat(pid)
        .ok_or_else(|| io::Error::other("/proc can't be read"))?
        .began;
    Ok(Process { pid, began })
}

/// Ends these at once, and waits until they are gone.
pub fn kill(processes: impl IntoIterator<Item = Process>) -> Result<(), String> {
    let alive_ones = || processes.into_iter().filter(|process| alive(*process));
    let all: Vec<Process> = alive_ones().collect();
    if all.is_empty() {
        return Ok(());
    }
    // Without `unsafe` or another crate, only a program can send a signal. If one of them has just ended, it complains.
    let pids = all.iter().map(|process| process.pid.to_string());
    let killed = Command::new("kill").arg("-9").args(pids).output();
    killed.map_err(|why| format!("can't run kill: {why}"))?;
    wait_for_end(&all)
}

/// Waits until all of these are gone.
pub fn wait_for_end(processes: &[Process]) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(5);
    while let Some(process) = processes.iter().find(|process| alive(**process)) {
        if Instant::now() > end {
            return Err(format!("process {} doesn't end", process.pid));
        }
        thread::sleep(SOON);
    }
    Ok(())
}

/// The list of programs that should run. `None` if nothing was started.
pub fn read_list(instance: &Instance) -> Result<Option<List>, String> {
    read_json(&instance.folder().join("run/programs.json"))
}

pub fn write_list(instance: &Instance, list: Option<&List>) -> Result<(), String> {
    write_json(&instance.folder().join("run/programs.json"), list)
}

/// Who records, if somebody does.
pub fn read_recorder(instance: &Instance) -> Result<Option<Process>, String> {
    let recorder: Option<Process> = read_json(&instance.folder().join("run/record.json"))?;
    // It ends with Ctrl-C, and can't tidy up then.
    Ok(recorder.filter(|process| alive(*process)))
}

pub fn write_recorder(instance: &Instance, process: Option<&Process>) -> Result<(), String> {
    write_json(&instance.folder().join("run/record.json"), process)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<Option<T>, String> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("can't read {}: {why}", super::outside(path))),
    };
    let read = serde_json::from_slice(&text);
    let read =
        read.map_err(|why| format!("{} is broken: {why}. Delete it", super::outside(path)))?;
    Ok(Some(read))
}

/// Another `sim` may read it at the same time, so it is there as a whole or not at all.
fn write_json(path: &std::path::Path, value: Option<&impl serde::Serialize>) -> Result<(), String> {
    let written = match value {
        None => match fs::remove_file(path) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        },
        Some(value) => {
            let new = path.with_extension(format!("{}.new", std::process::id()));
            let text = serde_json::to_vec(value).map_err(io::Error::other);
            text.and_then(|text| fs::write(&new, text))
                .and_then(|()| fs::rename(&new, path))
        }
    };
    written.map_err(|why| super::unwritable(path, &why.to_string()))
}
