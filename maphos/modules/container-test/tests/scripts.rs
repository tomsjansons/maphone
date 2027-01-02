//! The scripts of `maphos/check` that can be tried from inside.

use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

/// `xargs` stops at once when a program ends with 255, and the tests after it would never run.
#[test]
fn a_test_that_ends_with_255_does_not_stop_the_others() {
    let folder = env::temp_dir().join(format!("tests-sh-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    // The script keeps its output there. It is there already, unless somebody runs this test alone.
    fs::create_dir_all("/tmp/tests").unwrap();
    let program = folder.join("bad");
    fs::write(&program, "#!/bin/sh\necho why it failed\nexit 255\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

    let line = format!("{} {}", folder.display(), program.display());
    let output = Command::new("sh")
        .args(["/maphone/maphos/scripts/tests.sh", "one", &line])
        .output()
        .unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("FAILED with 255"), "{said}");
    assert!(said.contains("why it failed"), "{said}");
    assert_eq!(output.status.code(), Some(1));
    fs::remove_dir_all(folder).unwrap();
}
