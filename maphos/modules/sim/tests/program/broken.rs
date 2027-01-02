//! What is left when something went wrong, and that it stops nobody.
use super::*;

/// `ulimit` lets no file grow, as on a full disk. The signal for that is ignored, so that only writing fails.
#[test]
fn a_full_disk_leaves_nobody_running_unlisted() {
    let phone = Phone::start();
    phone.does("kill phone");
    let restart = "trap '' XFSZ; ulimit -f 0; exec \"$0\" --instance \"$1\" restart phone";
    let mut full = Command::new("sh");
    full.args(["-c", restart, env!("CARGO_BIN_EXE_sim")])
        .arg(&phone.0);
    let (_, why) = run(&mut full).unwrap_err();
    assert!(why.contains("can't write"), "{why}");
    assert_eq!(phone.processes().len(), 3);
    // Nothing of the try is left either.
    let files = fs::read_dir(phone.0.join("run")).unwrap();
    let mut files = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    assert!(files.all(|name| !name.ends_with(".new")));
    phone.does("restart phone");
    phone.does("expect \"Contacts\"");
}

#[test]
fn a_broken_or_older_list_does_not_stop_start() {
    for list in ["{\"running\":", "{\"programs\":[1,2]}"] {
        let phone = Phone::nothing();
        let path = phone.0.join("run/programs.json");
        fs::create_dir(phone.0.join("run")).unwrap();
        fs::write(&path, list).unwrap();
        fs::write(phone.0.join("run/record.json"), list).unwrap();
        phone.does("start --headless");
        phone.does("expect \"Contacts\"");

        // If it breaks while they run, they are found all the same.
        fs::write(&path, list).unwrap();
        let why = phone.fails("battery 3");
        assert!(why.contains("is broken, or from another version"), "{why}");
        assert!(why.contains("End what runs with maphos/sim stop"), "{why}");
        assert!(phone.fails("start --headless").contains("runs already"));
        assert_eq!(phone.processes().len(), 4);
        assert!(phone.does("stop").contains("stopped."));
        assert_eq!(phone.processes(), [""; 0]);
    }
}

/// As after the laptop was turned off.
#[test]
fn when_all_are_gone_nothing_runs() {
    let phone = Phone::start();
    for program in ["world", "phone", "test-screen", "controls"] {
        phone.crash(program);
    }
    while !phone.processes().is_empty() {
        std::thread::yield_now();
    }
    assert!(phone.fails("battery 3").contains("nothing runs here"));
    phone.does("reset");
    assert_eq!(phone.processes(), [""; 0]);
    phone.does("start --headless");
}

#[test]
fn a_name_that_was_never_used_leaves_no_folder() {
    let phone = Phone::nothing();
    let folder = phone.0.join("typo");
    let (_, why) = run(sim(&folder).args(["battery", "3"])).unwrap_err();
    assert!(
        why.contains("Start it with maphos/sim start --headless --name typo"),
        "{why}"
    );
    run(sim(&folder).arg("stop")).unwrap();
    assert!(!folder.exists());
}

/// Without `kill` nothing can be ended. Why it didn't start is still what matters most.
#[test]
fn why_it_did_not_start_is_said_even_if_it_cannot_be_ended() {
    let phone = Phone::nothing();
    fs::create_dir_all(phone.0.join("run/phone.sock")).unwrap();
    let mut start = sim(&phone.0);
    start.args(["start", "--headless"]).env("PATH", "/none");
    let (_, why) = run(&mut start).unwrap_err();
    let (first, also) = why.split_once("\nAnd what was started").unwrap();
    assert!(first.contains("phone has ended by itself."), "{why}");
    assert!(also.contains("can't run kill"), "{why}");
}

#[test]
fn a_recording_that_cannot_start_leaves_no_file() {
    let phone = Phone::start();
    let file = phone.0.join("mine.scenario");
    phone.does("kill screen");
    let why = phone.fails("record mine.scenario");
    assert!(why.contains("without the screen"), "{why}");
    assert!(!file.exists());
    phone.does("restart screen");
    let mut recorder = phone.record(&file);

    // Whoever reads it finds the old one or the new one, and both are whole.
    let mut old = BufReader::new(fs::File::open(&file).unwrap());
    let before = fs::read_to_string(&file).unwrap();
    phone.does("battery 33");
    let mut read = String::new();
    std::io::Read::read_to_string(&mut old, &mut read).unwrap();
    assert_eq!(read, before);
    assert_eq!(fs::read_to_string(&file).unwrap(), before + "battery 33\n");
    phone.does("record --stop");
    assert!(recorder.wait().unwrap().success());

    let why = phone.fails("record no/folder.scenario");
    assert!(why.contains("can't write"), "{why}");
}
