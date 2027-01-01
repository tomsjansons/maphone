//! A core that nobody lists would never be fuzzed, and nobody would notice.

use std::process::Command;

use serde_json::Value;

#[test]
fn every_core_is_listed() {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let workspace: Value = serde_json::from_slice(&output.stdout).unwrap();
    let crates = workspace["packages"].as_array().unwrap();
    // This one is among them, so the list isn't empty by mistake.
    assert!(crates.iter().any(|one| one["name"] == "fuzz"));

    let missing: Vec<&str> = crates
        .iter()
        .filter(|one| one["features"].get("fuzz").is_some())
        .map(|one| one["name"].as_str().unwrap())
        .filter(|name| fuzz::TARGETS.iter().all(|target| target.name != *name))
        .collect();
    assert!(
        missing.is_empty(),
        "these have the feature `fuzz`, but aren't in TARGETS in modules/fuzz/src/lib.rs: {missing:?}"
    );
}
