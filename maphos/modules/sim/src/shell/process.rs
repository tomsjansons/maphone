//! Starting and ending the programs. Each `sim` is a process of its own, so nobody here is their parent for long.
use crate::{List, Options, Process, Stat, name};
use scenario::Program;
use std::fs::{self, File, TryLockError};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::string::{String, ToString};
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{format, io, thread};
use wire::shell::Instance;

/// Between two looks at something that is about to happen.
pub const SOON: Duration = Duration::from_micros(200);
/// Nobody starts or ends programs for so long, unless something is wrong.
const LOCKED: Duration = Duration::from_secs(20);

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
pub fn printed(instance: &Instance, program: Program) -> PathBuf {
    instance.log(name(program)).with_extension("txt")
}

/// Starts a program. It goes on when this one ends, and holds neither the terminal nor the folder.
pub fn spawn(instance: &Instance, program: Program, options: &Options) -> io::Result<Process> {
    let prints = File::options()
        .create(true)
        .append(true)
        .open(printed(instance, program))?;
    // Our own file, also when a newer one has been built in its place.
    let mut child = Command::new("/proc/self/exe")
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
    let Some(Stat { began, .. }) = stat(pid) else {
        // Nobody could find it again.
        let _ = child.kill();
        return Err(io::Error::other("/proc can't be read"));
    };
    Ok(Process { pid, began })
}

/// The programs of this instance that run, whoever has started them. For when the list can't be read.
pub fn find(instance: &Instance) -> Vec<(Program, Process)> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    let all = all.filter_map(|one| {
        let pid = one.file_name().to_str()?.parse().ok()?;
        let words = fs::read(one.path().join("cmdline")).ok()?;
        let mut words = words.split(|byte| *byte == 0);
        let called = words.next()?;
        let program = Program::ALL
            .into_iter()
            .find(|program| name(*program).as_bytes() == called)?;
        let folder = instance.folder().as_os_str().as_bytes();
        let ours = words.next()? == b"--instance" && words.next()? == folder;
        let Stat { began, alive } = stat(pid)?;
        (ours && alive).then_some((program, Process { pid, began }))
    });
    all.collect()
}

/// Only one command at a time may change what runs in an instance. Others wait here until this is dropped.
pub fn lock(instance: &Instance) -> Result<File, String> {
    let path = instance.folder().join("run/lock");
    let file = File::options()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|why| super::unwritable(&path, &why.to_string()))?;
    let end = Instant::now() + LOCKED;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < end => thread::sleep(SOON),
            Err(TryLockError::WouldBlock) => {
                let secs = LOCKED.as_secs();
                return Err(format!(
                    "another command has been starting or ending programs here for {secs} s"
                ));
            }
            Err(TryLockError::Error(why)) => {
                return Err(format!("can't lock {}: {why}", super::outside(&path)));
            }
        }
    }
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

/// Who records, if somebody does. If the file can't be read, it isn't from this version, and so nobody who still runs.
pub fn read_recorder(instance: &Instance) -> Option<Process> {
    let recorder = read_json(&instance.folder().join("run/record.json"));
    // It ends with Ctrl-C, and can't tidy up then.
    recorder.ok()?.filter(|process| alive(*process))
}

pub fn write_recorder(instance: &Instance, process: Option<&Process>) -> Result<(), String> {
    write_json(&instance.folder().join("run/record.json"), process)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("can't read {}: {why}", super::outside(path))),
    };
    let read = serde_json::from_slice(&text);
    let read = read.map_err(|why| {
        let path = super::outside(path);
        format!("{path} is broken, or from another version: {why}")
    })?;
    Ok(Some(read))
}

/// Another `sim` may read it at the same time, so it is there as a whole or not at all.
fn write_json(path: &Path, value: Option<&impl serde::Serialize>) -> Result<(), String> {
    let written = match value {
        None => match fs::remove_file(path) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        },
        Some(value) => {
            let text = serde_json::to_vec(value).map_err(io::Error::other);
            text.and_then(|text| replace(path, &text))
        }
    };
    written.map_err(|why| super::unwritable(path, &why.to_string()))
}

/// Writes a file, in place of an old one. Whoever reads it finds the old or the new one, and never a part.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    beside(path, bytes, |new| fs::rename(new, path))
}

/// The same for a file that isn't there yet. If one is, it stays as it is, and this fails.
pub fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    beside(path, bytes, |new| fs::hard_link(new, path))
}

/// Whether a file could be written here. Leaves nothing.
pub fn can_write(path: &Path) -> io::Result<()> {
    beside(path, b"", |_| Ok(()))
}

/// Writes another file in the same folder first. Whatever happens, that one doesn't stay.
fn beside(path: &Path, bytes: &[u8], then: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let new = path.with_file_name(format!(".{name}.{}.new", std::process::id()));
    let done = fs::write(&new, bytes).and_then(|()| then(&new));
    let _ = fs::remove_file(&new);
    done
}
