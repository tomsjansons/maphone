#!/bin/sh
# The inside of maphos/check: everything, or `fuzz` with its words.
set -eu
cd /maphone/maphos
export CARGO_NET_OFFLINE=true
build=/maphone/build/maphos

step() {
	echo "== $*"
}

# Builds the fuzzer, and leaves it where a second run that builds at the same time can't change it.
build_fuzzer() {
	step Building the fuzzer
	mkdir -p "$build/fuzz"
	exec 9>"$build/fuzz/build.lock"
	flock 9
	# Our code tells libFuzzer which branches it takes and what it compares. Ordinary Rust can do that,
	# only the sanitizers would need nightly. With --target, build scripts are left out of it.
	see='-Cpasses=sancov-module'
	for option in level=4 inline-8bit-counters pc-table trace-compares; do
		see="$see -Cllvm-args=-sanitizer-coverage-$option"
	done
	host=$(rustc --print host-tuple)
	RUSTFLAGS=$see cargo build --quiet --locked -p fuzz --bin fuzz-engine --profile fuzz --target "$host"
	cargo build --quiet --locked -p fuzz --bin fuzz
	cp "$CARGO_TARGET_DIR/$host/fuzz/fuzz-engine" "$CARGO_TARGET_DIR/debug/fuzz" /tmp/
	exec 9>&-
	export MAPHOS_FUZZ_ENGINE=/tmp/fuzz-engine MAPHOS_FUZZ_DIR="$build/fuzz"
}

if [ "${1:-}" = fuzz ]; then
	shift
	build_fuzzer
	case ${1:-} in
	repeat) ;;
	*) set -- long "$@" ;;
	esac
	exec /tmp/fuzz "$@"
fi

step Formatting
cargo fmt --all --check
step Clippy
cargo clippy --quiet --locked --workspace --all-targets --all-features -- -D warnings
build_fuzzer
step Tests
cargo test --quiet --locked --workspace --all-features
step Fuzzing, the short round
/tmp/fuzz short
step All good
