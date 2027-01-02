# Shared by `sim` and `check`, which set $root to the repository. Starts Alpine with Podman.
# shellcheck shell=sh disable=SC2154

# Nobody is home in here but the phone's own user, mapped to the one on the laptop. So files it
# makes belong to you. Only these two folders are visible, see "Container" in README.md.
# The source can only be read, unless $source says otherwise: `check` and `sim` are in it, and run
# on the laptop. --no-hosts, because Podman would copy the laptop's /etc/hosts. Alpine's own has localhost.
source=ro
box() (
	last_box "$@"
)

# The same, in place of this script. Then whoever ends the script ends the container too.
last_box() {
	exec podman run --rm --init --pull=never --no-hosts \
		--userns=keep-id:uid=1000,gid=1000 --cap-drop=all --security-opt=no-new-privileges \
		--ulimit core=0 --workdir "$(inside)" \
		--volume "$root/maphos:/maphone/maphos:$source" \
		--volume "$root/build/maphos:/maphone/build/maphos" \
		--env "MAPHOS_ROOT=$root" \
		--env CARGO_HOME=/maphone/build/maphos/cargo \
		--env CARGO_TARGET_DIR=/maphone/build/maphos/target \
		--env "CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}" --env RUST_TEST_THREADS=4 \
		"$@"
}

fail() {
	echo "$(basename "$0"): $*" >&2
	exit 1
}

# Where we are, as the container calls it. So names of files mean the same as outside.
inside() {
	here=$(pwd -P)
	case $here/ in
	"$root"/maphos/* | "$root"/build/maphos/*) echo "/maphone${here#"$root"}" ;;
	*) echo /maphone ;;
	esac
}

# Sets $image, and builds it if there is none for this Containerfile.
prepare() {
	command -v podman >/dev/null || fail "podman is missing. Install it with your package manager."
	[ "$(id -u)" != 0 ] || fail "don't run this as root. Podman works for normal users."
	mkdir -p "$root/build/maphos"
	image=localhost/maphos-dev:$(sha256sum <"$root/maphos/Containerfile" | cut -c1-12)
	podman image exists "$image" && return
	# One at a time, also from other copies of the repository.
	exec 9>"${XDG_RUNTIME_DIR:-/tmp}/maphos-image-$(id -u).lock"
	flock 9
	if ! podman image exists "$image"; then
		echo "Building the image, which takes a minute and needs the internet ..." >&2
		podman build --platform linux/amd64 --quiet --tag "$image" - \
			<"$root/maphos/Containerfile" >&2 9>&- ||
			fail "the image could not be built, see above"
	fi
	exec 9>&-
}

# Gets what Cargo.lock names and isn't here yet. Only this step has the internet.
fetch() {
	# shellcheck disable=SC2016 # the container fills this in
	wanted='cargo fetch --quiet --locked --target "$(rustc --print host-tuple)"'
	box --network=none --workdir /maphone/maphos "$image" \
		sh -c "$wanted --offline" 2>/dev/null && return
	echo "Downloading what Cargo.lock names ..." >&2
	box --workdir /maphone/maphos "$image" sh -c "$wanted" ||
		fail "could not get the crates, see above. If Cargo.lock has to change because of a new module" \
			"or crate, run: maphos/check cargo fetch"
}
