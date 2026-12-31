#!/bin/sh
# Get ready for scripts/build_kernel.sh. Safe to run again.
#
# 1. kernel/linux: download the Linux commit this repository pins
# 2. build/linux: a second checkout of it, with kernel/patches applied
# 3. maphone-kbuild: the container image with the compiler
set -eu
cd "$(dirname "$0")/.."
tree=$PWD/build/linux

# Only this commit: without --depth, git downloads all of Linux's history (over 5 GB).
# .gitmodules says "update = none" so nothing else does that by accident.
git submodule update --init --checkout --depth 1 kernel/linux
base=$(git -C kernel/linux rev-parse HEAD)

if [ ! -e "$tree" ]; then
	git -C kernel/linux worktree prune
	git -C kernel/linux worktree add --detach "$tree" "$base"
	GIT_COMMITTER_NAME=maphone GIT_COMMITTER_EMAIL=maphone@localhost \
		git -C "$tree" -c commit.gpgSign=false am "$PWD"/kernel/patches/*.patch
fi

# Compare what each patch changes, so a tree from older patches is noticed.
ids() { git patch-id --stable | cut -d' ' -f1; }
if ! git -C "$tree" merge-base --is-ancestor "$base" HEAD 2>/dev/null ||
	[ "$(git -C "$tree" format-patch --stdout "$base" | ids)" != "$(cat kernel/patches/*.patch | ids)" ]; then
	echo "build/linux does not match kernel/linux plus kernel/patches."
	echo "Save any work you have in it, then remove it and run this again:"
	echo "  git -C kernel/linux worktree remove --force '$tree'"
	exit 1
fi

docker build -t maphone-kbuild - <kernel/Containerfile
echo "Ready: build/linux is $(git -C "$tree" describe --always "$base") plus $(git -C "$tree" rev-list --count "$base..HEAD") patches"
