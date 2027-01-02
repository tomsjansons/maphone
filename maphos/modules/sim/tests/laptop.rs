//! `maphos/sim` itself, as it is called on the laptop. Podman isn't there in the container, so a small script stands in for it: it starts
//! nothing but our program, and writes down what it was asked for. What only the real one can do isn't tested.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const PODMAN: &str = r#"#!/bin/sh
# The container runs while the file `runs` is there. $TOP and $SIM come from the test.
echo "$*" >>"$TOP/asked"
case $1 in
image) exit 0 ;;
container)
	[ -e "$TOP/runs" ] || exit 1
	echo "true $TOP"
	exit 0
	;;
stop)
	rm "$TOP/runs"
	exit 0
	;;
run) case "$*" in *--detach*) : >"$TOP/runs" ;; esac ;;
esac
while [ $# -gt 0 ] && [ "$1" != /maphone/build/maphos/target/debug/sim ]; do shift; done
# Building and fetching.
[ $# -gt 0 ] || exit 0
folder=$TOP${3#/maphone}
shift 3
MAPHOS_ROOT=$TOP exec "$SIM" --instance "$folder" "$@"
"#;

/// A copy of the repository as far as `maphos/sim` needs it.
struct Laptop(PathBuf);

impl Laptop {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let top = std::env::temp_dir().join(format!("laptop-{}-{n}", std::process::id()));
        let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::create_dir_all(top.join("maphos/scripts")).unwrap();
        fs::create_dir(top.join("bin")).unwrap();
        for file in ["sim", "scripts/on-laptop.sh", "Containerfile"] {
            fs::copy(ours.join(file), top.join("maphos").join(file)).unwrap();
        }
        let podman = top.join("bin/podman");
        fs::write(&podman, PODMAN).unwrap();
        fs::set_permissions(&podman, fs::Permissions::from_mode(0o755)).unwrap();
        Self(top)
    }

    /// How it ended, and all it said.
    fn sim(&self, words: &[&str]) -> (i32, String) {
        let path = std::env::var("PATH").unwrap();
        let output = Command::new(self.0.join("maphos/sim"))
            .args(words)
            .current_dir(&self.0)
            .env("PATH", format!("{}:{path}", self.0.join("bin").display()))
            .env("TOP", &self.0)
            .env("SIM", env!("CARGO_BIN_EXE_sim"))
            .output()
            .unwrap();
        let said = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap(),
            String::from_utf8(said).unwrap(),
        )
    }

    #[track_caller]
    fn does(&self, words: &[&str]) -> String {
        let (code, said) = self.sim(words);
        assert_eq!(code, 0, "{words:?}: {said}");
        said
    }

    /// Ends with this, and says this.
    #[track_caller]
    fn fails(&self, words: &[&str], with: i32, says: &str) {
        let (code, said) = self.sim(words);
        assert_eq!(code, with, "{words:?}: {said}");
        assert!(said.contains(says), "{words:?}: {said}");
    }

    fn runs(&self) -> bool {
        self.0.join("runs").exists()
    }
}

impl Drop for Laptop {
    fn drop(&mut self) {
        if self.runs() {
            let _ = self.sim(&["stop"]);
        }
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn without_a_phone_wrong_words_are_still_named() {
    let laptop = Laptop::new();
    laptop.fails(&["sotp"], 2, "\"sotp\" is no command");
    laptop.fails(&["batery", "3"], 2, "Did you mean battery?");
    laptop.fails(&["stop", "now"], 2, "now is too much");
    laptop.fails(&["restart", "phnoe"], 2, "phnoe is no program");
    for words in [&["battery", "3"][..], &["restart", "phone"], &["tree"]] {
        let start = "nothing runs here. Start it with maphos/sim start --headless --name b\n";
        laptop.fails(&[words, &["--name", "b"]].concat(), 1, start);
    }
    // None of that has made a phone.
    assert!(!laptop.0.join("build/maphos/instances").exists());
    laptop.fails(
        &["play", laptop.0.join("top.scenario").to_str().unwrap()],
        1,
        &format!("Only files in {}/maphos/", laptop.0.display()),
    );
}

#[test]
fn a_phone_that_runs_is_only_stopped_by_stop() {
    let laptop = Laptop::new();
    laptop.does(&["start", "--headless"]);
    laptop.fails(&["start", "--headless"], 1, "phone is running already");
    laptop.fails(&["stop", "now"], 2, "now is too much");
    laptop.fails(&["sotp"], 2, "is no command");
    assert!(laptop.runs());
    laptop.does(&["battery", "33"]);
    laptop.does(&["restart", "phone"]);
    laptop.does(&["expect", "33 %"]);
    laptop.does(&["stop"]);
    assert!(!laptop.runs());
}

#[test]
fn reset_works_on_a_phone_that_is_stopped() {
    let laptop = Laptop::new();
    laptop.does(&["start", "--headless"]);
    laptop.does(&["text", "from", "dad", "Kad būsi mājās?"]);
    laptop.does(&["stop"]);
    laptop.does(&["reset"]);
    // Under its name, so that it can't be started in the meantime.
    let asked = fs::read_to_string(laptop.0.join("asked")).unwrap();
    let reset = asked.lines().last().unwrap();
    assert!(
        reset.starts_with("run ") && reset.contains(" --name maphos-phone "),
        "{reset}"
    );
    laptop.does(&["start", "--headless"]);
    laptop.does(&["expect", "No texts yet"]);
}
