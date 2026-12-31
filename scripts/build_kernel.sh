#!/bin/sh
# Build Linux 7.4 with kernel/base.config plus the named extra pieces.
# Usage: scripts/build_kernel.sh emulator    (or: phone)
# The source is expected in build/k/linux-7.4. Result: build/k/out-NAME/
set -eu
cd "$(dirname "$0")/.."
name=$1
docker run --rm -v "$PWD:/w" -w /w/build/k/linux-7.4 maphone-kbuild sh -euc '
	out=/w/build/k/out-'"$name"'
	mk() { make -s O=$out ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf- "$@"; }
	mkdir -p $out
	mk tinyconfig
	scripts/kconfig/merge_config.sh -m -O $out $out/.config /w/kernel/base.config /w/kernel/'"$name"'.config >$out/merge.log
	mk olddefconfig
	for want in $(grep -h "^CONFIG_" /w/kernel/base.config /w/kernel/'"$name"'.config); do
		grep -qxF "$want" $out/.config || echo "not set: $want"
	done
	mk -j$(nproc) zImage
	ls -l $out/arch/arm/boot/zImage $out/arch/arm/boot/Image | awk "{print \$5, \$9}"
' 2>&1 | grep -v "Emulate Docker"
