//! What the container promises. The rest of maphOS builds on it.

use std::{env, fs, io::ErrorKind, path::Path, thread};

use landlock::{
    ABI, AccessFs, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
};

/// The sandbox for apps will stand on this: a program takes away its own right to read.
#[test]
fn landlock_works() {
    let folder = env::temp_dir().join(format!("landlock-test-{}", std::process::id()));
    let (allowed, secret) = (folder.join("allowed"), folder.join("secret"));
    fs::create_dir_all(&allowed).unwrap();
    fs::write(allowed.join("note"), "hello").unwrap();
    fs::write(&secret, "secret").unwrap();

    // It holds for the thread that asks for it, and can't be taken back.
    let (allowed_path, secret_path) = (allowed.clone(), secret.clone());
    thread::spawn(move || {
        assert_eq!(fs::read_to_string(&secret_path).unwrap(), "secret");

        let reading = AccessFs::from_read(ABI::V1);
        let status = Ruleset::default()
            .handle_access(reading)
            .unwrap()
            .create()
            .unwrap()
            .add_rule(PathBeneath::new(
                PathFd::new(&allowed_path).unwrap(),
                reading,
            ))
            .unwrap()
            .restrict_self()
            .unwrap();
        assert_eq!(status.ruleset, RulesetStatus::FullyEnforced);

        let error = fs::read_to_string(&secret_path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        let note = fs::read_to_string(allowed_path.join("note")).unwrap();
        assert_eq!(note, "hello");
    })
    .join()
    .unwrap();

    // The other threads are as free as before.
    assert_eq!(fs::read_to_string(&secret).unwrap(), "secret");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn we_are_not_root() {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let ids = status.lines().find(|line| line.starts_with("Uid:"));
    assert_eq!(ids, Some("Uid:\t1000\t1000\t1000\t1000"));
    let rights = status.lines().find(|line| line.starts_with("CapEff:"));
    assert_eq!(rights, Some("CapEff:\t0000000000000000"));
}

#[test]
fn only_our_folders_are_visible() {
    let names = |folder: &str| {
        let entries = fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    assert_eq!(names("/maphone"), ["build", "maphos"]);
    assert_eq!(names("/maphone/build"), ["maphos"]);
    // The only home is the one of our own user, and it is empty but for what Alpine puts there.
    assert_eq!(names("/home"), ["phone"]);
}

/// `check` and `sim` are in there and run on the laptop, so nothing in here may change them.
#[test]
fn the_source_cannot_be_written() {
    for file in ["check", "sim", "scripts/on-laptop.sh", "Cargo.lock"] {
        let path = Path::new("/maphone/maphos").join(file);
        // Opening changes nothing, even if it works.
        let error = fs::OpenOptions::new().append(true).open(path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ReadOnlyFilesystem, "{file}");
    }
}

/// Podman would copy the laptop's, with the addresses of other machines.
#[test]
fn only_localhost_is_in_hosts() {
    let hosts = fs::read_to_string("/etc/hosts").unwrap();
    let mut names = hosts
        .lines()
        .flat_map(|line| line.split_whitespace().skip(1))
        .peekable();
    assert!(names.peek().is_some());
    assert!(names.all(|name| name.starts_with("localhost")), "{hosts}");
}

#[test]
fn there_is_no_network() {
    let devices = fs::read_dir("/sys/class/net").unwrap();
    let names: Vec<_> = devices.map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["lo"]);
}

#[test]
fn it_is_alpine() {
    let release = fs::read_to_string("/etc/alpine-release").unwrap();
    assert!(release.starts_with("3.23."));
    assert!(Path::new("/lib/ld-musl-x86_64.so.1").exists());
}
