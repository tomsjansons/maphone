//! libFuzzer with all targets in it. Started by the program `fuzz`. The command line belongs to
//! libFuzzer, so the rest comes as environment variables:
//! - `MAPHOS_FUZZ_TARGET`: which target.
//! - `MAPHOS_FUZZ_LAST`: a file that always holds the input being tried. When the stack is used up, the system
//!   ends the program before libFuzzer can save anything, and then this is all there is.
#![no_main]

use std::{env, fs::File, os::unix::fs::FileExt, sync::OnceLock};

static TARGET: OnceLock<fn(&[u8])> = OnceLock::new();
static LAST: OnceLock<File> = OnceLock::new();

libfuzzer_sys::fuzz_target!(
    init: {
        let name = env::var("MAPHOS_FUZZ_TARGET").unwrap_or_default();
        let target = fuzz::find(&name).expect("MAPHOS_FUZZ_TARGET names no target");
        TARGET.get_or_init(|| target.run);
        if let Some(path) = env::var_os("MAPHOS_FUZZ_LAST") {
            let file = File::create(path).expect("can't create the file in MAPHOS_FUZZ_LAST");
            LAST.get_or_init(|| file);
        }
    },
    |data: &[u8]| {
        if let Some(file) = LAST.get() {
            // The length comes first, because cutting the file each time would be slow.
            let length = (data.len() as u64).to_le_bytes();
            file.write_all_at(&length, 0)
                .and_then(|()| file.write_all_at(data, 8))
                .expect("can't write the file in MAPHOS_FUZZ_LAST");
        }
        if let Some(run) = TARGET.get() {
            run(data);
        }
    }
);
