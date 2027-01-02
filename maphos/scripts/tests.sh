#!/bin/sh
# All tests of the workspace, several programs at once. `cargo test` would run one after the other.
#
# tests.sh                         builds and runs them. Each says in one line how it went, or all it has to say if it failed
# tests.sh one LINE                runs one of them. Only for this script itself
set -eu

at_once=4
logs=/tmp/tests

if [ "${1:-}" = one ]; then
	# shellcheck disable=SC2086 # a line of the list: the folder, then the program and its words
	set -- $2
	folder=$1
	shift
	cd "$folder"
	# Without the number that cargo adds, and with the module: `world: program`.
	name=$(basename "$1" | sed 's/-[0-9a-f]*$//')
	name="$(basename "$folder"): $name"
	log=$(mktemp "$logs/XXXXXX")
	start=$(cut -d' ' -f1 /proc/uptime)
	result=0
	CARGO_MANIFEST_DIR=$folder "$@" >"$log" 2>&1 || result=$?
	seconds=$(echo "$start $(cut -d' ' -f1 /proc/uptime)" | awk '{ printf "%.1f", $2 - $1 }')
	# One at a time, so that no two are mixed.
	exec 9>"$logs/lock"
	flock 9
	if [ "$result" = 0 ]; then
		# A program without tests says 0, and isn't worth a line.
		passed=$(sed -n 's/^test result: ok. \([0-9]*\) passed.*/\1/p' "$log" | awk '{ n += $1 } END { print n + 0 }')
		[ "$passed" = 0 ] || echo "$name: $passed passed, $seconds s"
	else
		echo "$name: FAILED with $result after $seconds s"
		cat "$log"
		# Not with its own number: after 255, xargs would leave out the rest.
		exit 1
	fi
	exit 0
fi

mkdir -p "$logs"
# The list of programs is in the messages, and everything that people should read goes to stderr. Each line is a folder
# and a program. Cargo runs tests in the folder of their module, so the same is done here.
cargo test --quiet --locked --workspace --all-features --no-run --message-format=json-render-diagnostics >"$logs/messages"
sed -n '/"profile":{[^}]*"test":true}/s/.*"manifest_path":"\([^"]*\)\/Cargo.toml".*"executable":"\([^"]*\)".*/\1 \2/p' \
	"$logs/messages" | sort -u >"$logs/all"
# Those that fuzz take the longest. So they begin, and nobody waits for them at the end.
{ grep fuzz "$logs/all" && grep -v fuzz "$logs/all"; } >"$logs/list"
# If cargo ever says it in another way, this must not pass as "no test has failed".
[ "$(wc -l <"$logs/list")" -ge "$(find modules/*/tests -maxdepth 1 -name '*.rs' | wc -l)" ] || {
	echo "the list of test programs is too short, see scripts/tests.sh" >&2
	exit 1
}
# Examples in comments are tests too, and only cargo can run those.
echo "$PWD cargo test --quiet --locked --workspace --all-features --doc" >>"$logs/list"
# They share the processor, so each gets fewer threads.
export RUST_TEST_THREADS=2
xargs -P "$at_once" -I LINE sh "$0" one LINE <"$logs/list" || {
	echo "Some tests have failed, see above." >&2
	exit 1
}
