//! Runs the targets. See README.md, and `maphos/check`, which starts this.

use std::{
    env, fs, io,
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode, ExitStatus},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use fuzz::{EXAMPLES, TARGETS, Target, shrink};

/// The short round always starts here, so it is the same every time.
const SHORT_SEED: u32 = 1;
const LONG_SECONDS: u32 = 60;
const MAX_INPUT_BYTES: u32 = 4096;
/// One input may take this long. After that it counts as never ending.
const MAX_INPUT_SECONDS: u32 = 5;
const MAX_MEMORY_MB: u32 = 1024;
/// Each try starts the engine anew, which takes about 10 ms.
const SHRINK_TRIES: u32 = 1000;

const USAGE: &str = "usage: fuzz short [TARGET]
       fuzz long [TARGET] [SECONDS]
       fuzz repeat TARGET FILE";

enum Limit {
    Runs(u32),
    Seconds(u32),
}

fn main() -> ExitCode {
    let words: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let result = match words[..] {
        ["short"] => short(TARGETS),
        ["short", name] => named(name).and_then(short),
        ["long"] => long(TARGETS, LONG_SECONDS),
        ["long", word] => match word.parse() {
            Ok(seconds) => long(TARGETS, seconds),
            Err(_) => named(word).and_then(|targets| long(targets, LONG_SECONDS)),
        },
        ["long", name, seconds] => named(name).and_then(|targets| {
            let seconds = seconds
                .parse()
                .map_err(|_| format!("{seconds} is no number of seconds"))?;
            long(targets, seconds)
        }),
        ["repeat", name, file] => named(name).and_then(|targets| repeat(&targets[0], file)),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("fuzz: {message}");
            ExitCode::from(2)
        }
    }
}

fn named(name: &str) -> Result<&'static [Target], String> {
    [TARGETS, EXAMPLES]
        .into_iter()
        .flat_map(|list| list.chunks(1))
        .find(|one| one[0].name == name)
        .ok_or_else(|| {
            let names: Vec<&str> = TARGETS.iter().map(|target| target.name).collect();
            if names.is_empty() {
                return format!("there is no target {name}. There are none yet");
            }
            format!("there is no target {name}. There are: {}", names.join(", "))
        })
}

fn short(targets: &[Target]) -> Result<bool, String> {
    all(targets, SHORT_SEED, |target| Limit::Runs(target.short_runs))
}

fn long(targets: &[Target], seconds: u32) -> Result<bool, String> {
    // libFuzzer reads 0 as "without end".
    if seconds == 0 {
        return Err("fuzzing for 0 seconds does nothing".to_string());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let seed = now.map_or(SHORT_SEED, |time| time.subsec_nanos().max(1));
    all(targets, seed, |_| Limit::Seconds(seconds))
}

/// Tries every target, also after one has failed.
fn all(targets: &[Target], seed: u32, limit: impl Fn(&Target) -> Limit) -> Result<bool, String> {
    if targets.is_empty() {
        println!("No module is listed in modules/fuzz/src/lib.rs yet, so nothing was fuzzed.");
    }
    let mut good = true;
    for target in targets {
        good &= fuzz(target, seed, &limit(target))?;
    }
    Ok(good)
}

/// Fuzzes one target and says how it went. False when it found something.
fn fuzz(target: &Target, seed: u32, limit: &Limit) -> Result<bool, String> {
    let name = target.name;
    let work = WorkFolder::new(name).map_err(|e| format!("no folder to work in: {e}"))?;
    let (log, last, saved) = (
        work.0.join("log"),
        work.0.join("last"),
        work.0.join("saved"),
    );
    fs::create_dir(&saved).map_err(|e| format!("{}: {e}", saved.display()))?;

    let mut command = engine(name)?;
    command
        .env("MAPHOS_FUZZ_LAST", &last)
        .arg(format!("-seed={seed}"))
        .arg(format!("-artifact_prefix={}/", saved.display()));
    match limit {
        Limit::Runs(runs) => {
            command.arg(format!("-runs={runs}"));
        }
        Limit::Seconds(seconds) => {
            println!("{name}: fuzzing for {seconds} seconds, seed {seed}");
            // What it has learned is kept, and the next long round goes on from there.
            let corpus = folder().join("corpus").join(name);
            fs::create_dir_all(&corpus).map_err(|e| format!("{}: {e}", corpus.display()))?;
            command
                .arg(format!("-max_total_time={seconds}"))
                .arg(corpus);
        }
    }
    let start = Instant::now();
    let status = run_into(&mut command, &log)?;
    let seconds = start.elapsed().as_secs_f32();
    let log = read(&log)?;

    if !log.contains("inline 8-bit counters") {
        return Err(format!(
            "the engine doesn't see which code runs. Was it built by maphos/check?\n{log}"
        ));
    }
    if status.success() {
        let (runs, places) = reached(&log);
        println!("{name}: {runs} inputs, {places} places in the code reached, {seconds:.1} s");
        return Ok(true);
    }
    let Some((file_name, input)) = find(&saved, &last) else {
        return Err(format!("{name}: the engine ended with {status}\n{log}"));
    };
    println!("{name}: FOUND SOMETHING, seed {seed}, after {seconds:.1} s");
    println!("{}", what_happened(&log, status));

    let finds = folder().join("finds").join(name);
    fs::create_dir_all(&finds).map_err(|e| format!("{}: {e}", finds.display()))?;
    let file = finds.join(&file_name);
    keep(&file, &input)?;
    println!("The input, {} bytes: {}", input.len(), shown(&file));
    let mut best = file;
    // Not for those that never end: each try would take seconds.
    if !file_name.starts_with("timeout-") {
        let small = make_smaller(name, &input, &place(&log, status), &work.0)?;
        if small.len() < input.len() {
            best = finds.join(format!("{file_name}-small"));
            keep(&best, &small)?;
            println!("Made smaller, {} bytes: {}", small.len(), shown(&best));
        }
    }
    println!("Repeat it with:");
    println!("  maphos/check fuzz repeat {name} {}", shown(&best));
    Ok(false)
}

/// Runs one input and shows everything. True when nothing goes wrong.
fn repeat(target: &Target, file: &str) -> Result<bool, String> {
    let size = fs::metadata(file)
        .map_err(|e| format!("{file}: {e}"))?
        .len();
    println!("{}: trying {size} bytes from {file}", target.name);
    let status = engine(target.name)?
        .env("RUST_BACKTRACE", "1")
        .arg(file)
        .status()
        .map_err(|e| format!("can't start the engine: {e}"))?;
    if status.success() {
        println!("{}: nothing went wrong with this input", target.name);
    } else {
        println!("{}: FAILED. {}", target.name, ending(status));
    }
    Ok(status.success())
}

/// Looks for a smaller input that fails at the same place.
fn make_smaller(name: &str, input: &[u8], at: &str, work: &Path) -> Result<Vec<u8>, String> {
    let (file, log) = (work.join("try"), work.join("try-log"));
    let mut trouble = None;
    let small = shrink::shrink(input, SHRINK_TRIES, |input| {
        let result = keep(&file, input).and_then(|()| {
            let mut command = engine(name)?;
            command
                .arg(format!("-artifact_prefix={}/", work.display()))
                .arg(&file);
            let status = run_into(&mut command, &log)?;
            Ok(!status.success() && place(&read(&log)?, status) == at)
        });
        result.unwrap_or_else(|message| {
            trouble = Some(message);
            false
        })
    });
    trouble.map_or(Ok(small), Err)
}

fn keep(file: &Path, input: &[u8]) -> Result<(), String> {
    fs::write(file, input).map_err(|e| format!("can't write {}: {e}", file.display()))
}

fn read(log: &Path) -> Result<String, String> {
    let bytes = fs::read(log).map_err(|e| format!("{}: {e}", log.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// libFuzzer for one target, with the limits for all of them.
fn engine(name: &str) -> Result<Command, String> {
    let path = env::var_os("MAPHOS_FUZZ_ENGINE")
        .ok_or("MAPHOS_FUZZ_ENGINE must name the built fuzz-engine. Use maphos/check.")?;
    let mut command = Command::new(path);
    command
        .env("MAPHOS_FUZZ_TARGET", name)
        // Being nearer to what a compare wants counts as progress too. Without it, numbers of 8 and
        // 16 bits are hit only by chance. See README.md.
        .arg("-use_value_profile=1")
        .arg(format!("-max_len={MAX_INPUT_BYTES}"))
        // Long inputs from the start. Otherwise they are still shorter than 15 bytes after 20,000 runs, and nothing that
        // needs a few events in a row is ever tried. See README.md.
        .arg("-len_control=0")
        .arg(format!("-timeout={MAX_INPUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={MAX_MEMORY_MB}"));
    Ok(command)
}

fn run_into(command: &mut Command, log: &Path) -> Result<ExitStatus, String> {
    fs::File::create(log)
        .and_then(|file| {
            command.stdout(file.try_clone()?).stderr(file);
            command.status()
        })
        .map_err(|e| format!("can't start the engine: {e}"))
}

/// The input that failed and a name for it: as libFuzzer saved it, or else the last one tried.
fn find(saved: &Path, last: &Path) -> Option<(String, Vec<u8>)> {
    if let Some(entry) = fs::read_dir(saved).ok()?.flatten().next() {
        let name = entry.file_name().into_string().ok()?;
        return Some((name, fs::read(entry.path()).ok()?));
    }
    let content = fs::read(last).ok()?;
    let (length, rest) = content.split_first_chunk::<8>()?;
    let input = rest.get(..usize::try_from(u64::from_le_bytes(*length)).ok()?)?;
    // The seed of the short round never changes, so a name from the content is enough to
    // tell two finds apart.
    let hash = input.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Some((format!("killed-{hash:016x}"), input.to_vec()))
}

/// How many inputs were tried, and how many places in the code they reached.
fn reached(log: &str) -> (&str, &str) {
    let number = |word: &str| {
        log.rsplit_once(word)
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .unwrap_or("?")
    };
    (number("Done "), number(" cov: "))
}

/// The message of the panic, or else what libFuzzer or the system says.
fn what_happened(log: &str, status: ExitStatus) -> String {
    let panic: Vec<&str> = log
        .lines()
        .skip_while(|line| !line.starts_with("thread '"))
        .take_while(|line| !line.starts_with("note: ") && !line.starts_with("=="))
        .collect();
    if !panic.is_empty() {
        return panic.join("\n");
    }
    log.lines()
        .find(|line| line.starts_with("SUMMARY: "))
        .map_or_else(|| ending(status), str::to_string)
}

/// Where it failed: file and line of the panic. The message may differ from input to input.
fn place(log: &str, status: ExitStatus) -> String {
    log.split_once(" panicked at ")
        .and_then(|(_, rest)| rest.lines().next())
        .map_or_else(|| ending(status), str::to_string)
}

fn ending(status: ExitStatus) -> String {
    match status.signal() {
        Some(11) => "The system ended it with signal 11. Most likely a function calls itself without end, and the stack is used up.".to_string(),
        _ => format!("It ended with {status}."),
    }
}

/// Where finds and the corpus are kept.
fn folder() -> PathBuf {
    env::var_os("MAPHOS_FUZZ_DIR").map_or_else(|| PathBuf::from("fuzz"), PathBuf::from)
}

/// A path as it is called on the laptop, seen from the repository.
fn shown(path: &Path) -> String {
    let path = path.strip_prefix("/maphone").unwrap_or(path);
    path.display().to_string()
}

/// A folder of this run alone, gone when it ends. In memory, because every input is written there.
struct WorkFolder(PathBuf);

impl WorkFolder {
    fn new(name: &str) -> io::Result<Self> {
        let folder = format!("/dev/shm/maphos-fuzz-{}-{name}", std::process::id());
        fs::create_dir(&folder)?;
        Ok(Self(folder.into()))
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        // It goes away with the container anyway.
        let _ = fs::remove_dir_all(&self.0);
    }
}
