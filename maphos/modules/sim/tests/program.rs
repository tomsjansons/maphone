//! The command itself, as `maphos/sim` calls it in the container. Each test has its own folder, and they run at the same time.
//!
//! The time is made up, and nothing here sleeps, as each command ends when all is quiet. Two tests are different: the ones about recording
//! with the real clock. Of these one lets 20 ms of real time pass, and they must stay that short.
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "program/at_once.rs"]
mod at_once;
#[path = "program/broken.rs"]
mod broken;
#[path = "program/stand_in.rs"]
mod stand_in;

struct Phone(PathBuf);

/// Ends with what it printed, or with what it complained about.
type Said = Result<String, (i32, String)>;

fn sim(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sim"));
    command
        .arg("--instance")
        .arg(folder)
        .env_remove("MAPHOS_ROOT");
    command
}

fn run(command: &mut Command) -> Said {
    said(command.output().unwrap())
}

fn said(output: Output) -> Said {
    let text = |bytes| String::from_utf8(bytes).unwrap();
    match output.status.code() {
        Some(0) => Ok(text(output.stdout)),
        code => Err((code.unwrap(), text(output.stdout) + &text(output.stderr))),
    }
}

impl Phone {
    fn nothing() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sim-{}-{n}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn start() -> Self {
        let phone = Self::nothing();
        phone.does("start --headless");
        phone
    }

    fn tell(&self, words: &[&str]) -> Said {
        run(sim(&self.0).args(words).current_dir(&self.0))
    }

    /// A line as in a scenario, or words without quotes.
    #[track_caller]
    fn does(&self, line: &str) -> String {
        self.say(line)
            .unwrap_or_else(|why| panic!("{line}: {why:?}"))
    }

    #[track_caller]
    fn fails(&self, line: &str) -> String {
        self.say(line).expect_err(line).1
    }

    fn say(&self, line: &str) -> Said {
        if line.contains('"') {
            return self.tell(&[line]);
        }
        self.tell(&line.split(' ').collect::<Vec<_>>())
    }

    fn pid(&self, program: &str) -> String {
        let list = fs::read(self.0.join("run/programs.json")).unwrap();
        let list: serde_json::Value = serde_json::from_slice(&list).unwrap();
        list["running"][program]["pid"].to_string()
    }

    /// Ends a program as if it had crashed.
    fn crash(&self, program: &str) {
        let pid = self.pid(program);
        assert!(
            Command::new("kill")
                .args(["-9", &pid])
                .status()
                .unwrap()
                .success()
        );
    }

    /// Everything that runs in this folder.
    fn processes(&self) -> Vec<String> {
        // The blank ends it, or it would be that of sim-1-10 too.
        processes_with(&format!("{}\0", self.0.display()))
    }

    /// Records into this file, and is ready when this returns.
    #[track_caller]
    fn record(&self, file: &Path) -> Child {
        let recorder = sim(&self.0)
            .args(["record", file.to_str().unwrap()])
            .stdout(Stdio::piped())
            .spawn();
        let mut recorder = recorder.unwrap();
        let mut said = String::new();
        let mut out = BufReader::new(recorder.stdout.as_mut().unwrap());
        out.read_line(&mut said).unwrap();
        assert!(said.starts_with("recording into "), "{said}");
        recorder
    }
}

/// All processes with this in their command line.
fn processes_with(part: &str) -> Vec<String> {
    let all = fs::read_dir("/proc").unwrap().filter_map(Result::ok);
    let words = all.filter_map(|one| fs::read_to_string(one.path().join("cmdline")).ok());
    words.filter(|words| words.contains(part)).collect()
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.tell(&["stop"]);
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn it_starts_answers_and_leaves_nothing_behind() {
    let phone = Phone::start();
    assert_eq!(phone.processes().len(), 4);
    assert_eq!(
        phone.does("call from mum"),
        "call from mum -> call 1 from Mum: ringing here\n"
    );
    phone.does("tap \"Answer\"");
    phone.does("time +10s");
    phone.does("expect \"00:10\"");
    let said = phone.fails("expect \"00:11\"");
    assert!(
        said.contains(
            "FAILED: expected \"00:11\", but nothing is called that. The closest: \"00:10\""
        ),
        "{said}"
    );

    let tree: serde_json::Value = serde_json::from_str(&phone.does("tree --json")).unwrap();
    assert_eq!(tree["width"], 540);
    assert!(phone.does("tree").contains("Button \"Hang up\" at "));
    // A name alone is a file where the user is.
    let said = phone.does("screenshot now.png");
    let picture = phone.0.join("now.png");
    assert!(said.contains(picture.to_str().unwrap()), "{said}");
    assert!(fs::read(picture).unwrap().starts_with(b"\x89PNG"));
    let said = phone.fails("screenshot /there/is/none.png");
    assert!(
        said.contains("can't write /there/is/none.png: No such file"),
        "{said}"
    );
    let log = phone.does("log");
    assert!(
        log.contains("world       event") && log.contains("phone       effect"),
        "{log}"
    );

    let said = phone.fails("start --headless");
    assert!(
        said.contains("runs already. End it with maphos/sim stop"),
        "{said}"
    );
    phone.does("stop");
    assert_eq!(phone.processes(), [""; 0]);
    assert!(phone.does("stop").contains("nothing was running"));
    let said = phone.fails("battery 3");
    assert!(
        said.contains("nothing runs here. Start it with maphos/sim start --headless"),
        "{said}"
    );
}

#[test]
fn wrong_words_do_nothing() {
    let phone = Phone::nothing();
    let (code, said) = phone.tell(&["sotp"]).unwrap_err();
    assert_eq!(code, 2);
    assert!(said.contains("\"sotp\" is no command"), "{said}");
    assert!(said.contains("possible: start, stop"), "{said}");
    assert!(phone.does("help").contains("call from WHO"));
    assert_eq!(phone.processes(), [""; 0]);
}

#[test]
fn a_program_that_died_is_named() {
    let phone = Phone::start();
    phone.does("call from anna");
    phone.crash("phone");
    for line in ["battery 3", "tree"] {
        let said = phone.fails(line);
        assert!(said.contains("phone has ended by itself."), "{said}");
        // The end of its log, and what to do.
        assert!(said.contains("phone.jsonl:\n  {\"real_ms\":"), "{said}");
        assert!(
            said.contains("Start it again with maphos/sim restart phone --name sim-"),
            "{said}"
        );
    }
    phone.does("restart phone");
    phone.does("tap \"Answer\"");
    phone.crash("world");
    let said = phone.does("stop");
    assert!(said.contains("world has ended by itself."), "{said}");
    assert_eq!(phone.processes(), [""; 0]);
}

/// Nobody has a display here, or it isn't told.
#[test]
fn no_windows_without_a_display() {
    let phone = Phone::nothing();
    let mut start = sim(&phone.0);
    start.arg("start");
    for name in ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"] {
        start.env_remove(name);
    }
    let (_, said) = run(&mut start).unwrap_err();
    assert!(said.contains("no display to show a window on"), "{said}");
    assert_eq!(phone.processes(), [""; 0]);
}

/// What a program prints before it gives up is what one wants to read.
#[test]
fn a_program_that_cannot_start_says_why() {
    let phone = Phone::nothing();
    // No socket can be there.
    fs::create_dir_all(phone.0.join("run/phone.sock")).unwrap();
    let said = phone.fails("start --headless");
    assert!(
        said.contains("phone has ended by itself.\nIt printed"),
        "{said}"
    );
    assert!(said.contains("phone: phone.sock: "), "{said}");
    assert_eq!(phone.processes(), [""; 0]);
}

#[test]
fn killed_on_purpose_and_back() {
    let phone = Phone::start();
    phone.does("call from anna");
    phone.does("tap \"Answer\"");
    phone.does("kill phone");
    phone.does("expect \"No connection\"");
    phone.does("kill world");
    let said = phone.fails("battery 3");
    assert!(
        said.contains(
            "world was killed or closed before. Start it again with maphos/sim restart world"
        ),
        "{said}"
    );
    phone.does("restart phone");
    phone.does("restart world");
    phone.does("restart screen");
    phone.does("expect \"Contacts\"");
}

#[test]
fn two_do_not_disturb_each_other() {
    let (one, other) = (Phone::start(), Phone::start());
    one.does("call from mum");
    other.does("battery 3");
    one.does("expect \"Mum\"");
    one.does("expect \"80 %\"");
    other.does("expect not \"Answer\"");
    other.does("expect \"3 %\"");
    one.does("stop");
    other.does("call from dad");
    other.does("expect \"Dad\"");
}

#[test]
fn reset_deletes_only_the_data_of_the_phone() {
    let phone = Phone::start();
    phone.does("text from dad \"Kad būsi mājās?\"");
    phone.does("battery 33");
    fs::write(phone.0.join("mine"), "mine").unwrap();
    phone.does("restart phone");
    phone.does("expect \"1 unread text\"");
    phone.does("reset");
    phone.does("expect \"No texts yet\"");
    phone.does("expect \"Call Mum\"");
    // The world goes on.
    phone.does("expect \"33 %\"");
    assert!(phone.0.join("mine").exists() && phone.0.join("log/phone.jsonl").exists());

    phone.does("text from dad \"Kad būsi mājās?\"");
    phone.does("stop");
    phone.does("reset");
    phone.does("start --headless --size modern --theme dark");
    phone.does("expect \"No texts yet\"");
    assert!(phone.does("tree").starts_with("screen 1080x2400"));
}

/// Plays one file with this text, and gives what was printed.
#[track_caller]
fn play(folder: &Path, text: &str) -> Said {
    let file = folder.join("one.scenario");
    fs::write(&file, text).unwrap();
    played(sim(&folder.join("kept")).arg("play").arg(file))
}

/// Playing leaves no program and no phone behind, however it went.
#[track_caller]
fn played(command: &mut Command) -> Said {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    let phones = format!("maphos-play-{}-", child.id());
    let output = child.wait_with_output().unwrap();
    assert_eq!(processes_with(&phones), [""; 0]);
    let left = fs::read_dir(std::env::temp_dir()).unwrap();
    let left = left.map(|one| one.unwrap().file_name().into_string().unwrap());
    let left: Vec<String> = left.filter(|name| name.starts_with(&phones)).collect();
    assert_eq!(left, [""; 0]);
    said(output)
}

#[test]
fn a_scenario_that_fails_keeps_what_is_needed() {
    let folder = &Phone::nothing();
    let kept = folder.0.join("kept/one");
    let (code, said) =
        play(&folder.0, "call from mum\n\nexpect \"Answre\"\nbattery 3").unwrap_err();
    assert_eq!(code, 1);
    for part in [
        "FAILED  ",
        "line 3: expect \"Answre\" -> FAILED: expected \"Answre\", but nothing is called that. The closest: \"Answer\"",
        &format!(
            "kept in {}: log.txt, tree.txt, tree.json, screen.png",
            kept.display()
        ),
        "0 passed, 1 failed",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    let read = |name: &str| fs::read_to_string(kept.join(name)).unwrap();
    assert!(read("log.txt").contains("call_from"));
    assert!(read("tree.txt").contains("Button \"Answer\""));
    assert!(read("tree.json").contains("\"theme\""));
    assert!(
        fs::read(kept.join("screen.png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );

    // A screen that isn't there leaves the rest.
    let (_, said) = play(&folder.0, "kill screen\nexpect \"Contacts\"").unwrap_err();
    assert!(
        said.contains(
            "screen was killed or closed before. Start it again with the line: restart screen"
        ),
        "{said}"
    );
    assert!(said.contains("one: log.txt\n"), "{said}");

    // When it passes, nothing old is left. Pictures that it asked for are there.
    assert!(
        play(&folder.0, "expect \"Contacts\"")
            .unwrap()
            .contains("1 passed, 0 failed")
    );
    assert!(!kept.exists());
    let said = play(&folder.0, "screenshot a.png").unwrap();
    assert!(
        said.contains(", pictures in ") && kept.join("a.png").exists(),
        "{said}"
    );

    // Nothing is played if a line can't be read, and all of those are named.
    let (_, said) = play(&folder.0, "batery 3\nstart\n").unwrap_err();
    assert!(
        said.contains("line 1: batery") && said.contains("line 2: start"),
        "{said}"
    );
    let (_, said) = run(sim(&folder.0).args(["play", "/no/such.scenario"])).unwrap_err();
    assert!(said.contains("can't read /no/such.scenario"), "{said}");
    // The laptop has the repository in another place, and its name is the one that helps.
    let mut play = sim(&folder.0);
    play.args(["play", "/maphone/no.scenario"]);
    let (_, said) = run(play.env("MAPHOS_ROOT", "/laptop")).unwrap_err();
    assert!(
        said.contains("FAILED  /laptop/no.scenario\n  can't read /laptop/no.scenario"),
        "{said}"
    );
    assert!(
        said.contains(
            "Only files in /laptop/maphos/ and /laptop/build/maphos/ can be seen from here"
        ),
        "{said}"
    );
}

/// Everything that is done, by several commands, is the same when it is done again.
#[test]
fn what_was_recorded_gives_the_same_screen() {
    let phone = Phone::start();
    let file = phone.0.join("mine.scenario");
    let name = file.to_str().unwrap();
    let mut recorder = phone.record(&file);
    assert!(
        phone
            .fails("record other")
            .contains("somebody records here already. End that with")
    );
    for line in [
        "call from anna",
        "tap \"Answer\"",
        "time +3s",
        "text from dad \"Kad būsi mājās?\"",
        "kill phone",
        "time +1m",
        "restart phone",
        "tap button \"Hang up\"",
        "tap \"Close\"",
        "kill screen",
        "restart screen",
        "tap \"Texts with Dad\"",
        "tap \"Message\"",
        "type \"Pēc\"",
        "press backspace",
        "type \"c stundas\"",
        "press enter",
        "time +2s",
    ] {
        phone.does(line);
    }
    let before = fs::read_to_string(&file).unwrap();
    phone.does("record --stop");
    assert!(recorder.wait().unwrap().success());
    let recorded = fs::read_to_string(&file).unwrap();
    // It was whole already, so Ctrl-C would have done no harm.
    assert_eq!(recorded, before);
    assert!(phone.fails("record --stop").contains("nobody records here"));
    assert!(
        phone
            .fails(&format!("record {name}"))
            .contains("is there already")
    );

    let again = Phone::start();
    for line in recorded.lines().filter(|line| !line.starts_with('#')) {
        assert!(again.tell(&[line]).is_ok(), "{line}");
    }
    assert_eq!(
        again.does("tree --style"),
        phone.does("tree --style"),
        "{recorded}"
    );
    phone.does("expect \"Pēc stundas\"");
    assert!(played(sim(&phone.0.join("kept")).args(["play", name])).is_ok());
}

/// With the laptop's clock, what was done has times. And `stop` ends a recording too.
#[test]
fn recording_with_the_real_clock() {
    let phone = Phone::nothing();
    phone.does("start --headless --clock real");
    let file = phone.0.join("mine.scenario");
    let mut recorder = phone.record(&file);
    phone.does("time +20ms");
    phone.does("tap \"Dialer\"");
    phone.does("stop");
    assert!(recorder.wait().unwrap().success());
    let recorded = fs::read_to_string(&file).unwrap();
    let (_, after) = recorded.split_once("# What happened:\n").unwrap();
    let lines: Vec<&str> = after.lines().collect();
    assert!(
        lines[0].starts_with("time +") && lines[1] == "tap \"Dialer\"",
        "{recorded}"
    );
    assert!(!after.contains("kill"), "{recorded}");
}

/// As with two windows, but by command. What is clicked in the controls is written down as what it did.
#[test]
fn clicks_on_both_screens_give_the_same_again() {
    let phone = Phone::nothing();
    phone.does("start --headless --clock real --utc-offset 180");
    let file = phone.0.join("mine.scenario");
    let mut recorder = phone.record(&file);
    for line in [
        // It goes on by itself, and would be another one a moment later.
        "controls tap \"Device time\"",
        "controls tap \"Anna calls\"",
        "tap \"Answer\"",
        "controls tap \"+1 min\"",
        "controls tap \"Battery -10\"",
        "tap \"Hang up\"",
        "expect \"Call ended\"",
        "tap \"Close\"",
        "controls tap \"Text\"",
        "controls type \"Kad būsi mājās?\"",
        "controls tap \"Dad texts\"",
        "controls tap \"Fault call-start\"",
        "controls tap \"Anna calls\"",
    ] {
        phone.does(line);
    }
    phone.does("record --stop");
    assert!(recorder.wait().unwrap().success());
    let recorded = fs::read_to_string(&file).unwrap();
    assert!(!recorded.contains("controls"), "{recorded}");
    assert!(recorded.contains("\ncall from Anna\n"), "{recorded}");
    assert!(recorded.contains(" +03:00\n"), "{recorded}");
    // A minute was skipped, and the clock of the recorder with it.
    let minutes = recorded.matches("\ntime skip 1m\n").count();
    assert_eq!(minutes, 1, "{recorded}");

    let again = Phone::start();
    for line in recorded.lines().filter(|line| !line.starts_with('#')) {
        assert!(again.tell(&[line]).is_ok(), "{line}");
    }
    assert_eq!(
        again.does("tree --style"),
        phone.does("tree --style"),
        "{recorded}"
    );
    // All but the first line, which has the time.
    let situation = |phone: &Phone| {
        let said = phone.does("situation");
        let (_, rest) = said.split_once("battery: ").unwrap();
        rest.to_owned()
    };
    assert_eq!(situation(&again), situation(&phone), "{recorded}");
}

/// Step by step this ends differently: the phone gives up after 5 seconds, asks again, and the call is 5 seconds long. Here it hears of the
/// whole minute at once, and the call is as long as that.
#[test]
fn what_was_skipped_is_skipped_when_played() {
    let phone = Phone::start();
    let file = phone.0.join("mine.scenario");
    let mut recorder = phone.record(&file);
    for line in [
        "controls tap \"Anna calls\"",
        "tap \"Answer\"",
        "controls tap \"Requests are ignored\"",
        "controls tap \"Fault call-hang-up\"",
        "tap \"Hang up\"",
        "controls tap \"+1 min\"",
        "expect \"01:00\"",
    ] {
        phone.does(line);
    }
    phone.does("record --stop");
    assert!(recorder.wait().unwrap().success());
    let recorded = fs::read_to_string(&file).unwrap();
    let tree = |recorded: &str| {
        let again = Phone::start();
        for line in recorded.lines().filter(|line| !line.starts_with('#')) {
            assert!(again.tell(&[line]).is_ok(), "{line}");
        }
        again.does("tree")
    };
    assert_eq!(tree(&recorded), phone.does("tree"), "{recorded}");
}

/// The scenarios of maphOS. They are kept as tests, and as examples of how to write one.
#[test]
fn the_scenarios_pass() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let mut files: Vec<PathBuf> = files.collect();
    files.sort();
    assert!(files.len() >= 17);
    for file in &files {
        let text = fs::read_to_string(file).unwrap();
        assert!(
            text.starts_with("# "),
            "{} doesn't say what it shows",
            file.display()
        );
    }
    // Here and not in a folder of the test, so that what has failed is still there afterwards.
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let build = target.and_then(|target| Some(target.parent()?.to_owned()));
    let kept = build.unwrap_or_else(std::env::temp_dir).join("play");
    if let Err((_, said)) = played(sim(&kept).arg("play").args(files)) {
        panic!("{said}");
    }
}
