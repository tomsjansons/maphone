#!/bin/sh
# Build QEMU with the MT6580's storage controller (emulator/) for
# scripts/test_storage_emulator.py. Runs on the laptop itself and takes a few minutes the
# first time. Needs gcc, ninja, python3, and the headers of glib and pixman.
set -eu
cd "$(dirname "$0")/.."
version=qemu-10.0.11
hash=22e410fe784021c535756350a811ee78ae71356546ff90f5418493448a34b871
root=$PWD
mkdir -p build/qemu/b; cd build/qemu
[ -e $version.tar.xz ] || curl -sSfLO https://download.qemu.org/$version.tar.xz
echo "$hash  $version.tar.xz" | sha256sum -c --quiet
if ! cmp -s "$root/emulator/qemu.patch" $version/applied.patch; then
	rm -rf $version
	tar xf $version.tar.xz
	patch -s -d $version -p1 <"$root/emulator/qemu.patch"
	ln -s "$root/emulator/mt6580-msdc.c" $version/hw/sd/
	cp "$root/emulator/qemu.patch" $version/applied.patch
fi
cd b
[ -e build.ninja ] || ../$version/configure --target-list=arm-softmmu --without-default-features \
	--enable-system --enable-tcg --disable-docs >configure.log
ninja qemu-system-arm >build.log || { tail -20 build.log; exit 1; }
echo "build/qemu/b/qemu-system-arm is ready"
