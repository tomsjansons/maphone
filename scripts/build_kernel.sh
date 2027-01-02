#!/bin/sh
# Build Linux 7.4 with our patches. First time: see docs/build.md
#
# scripts/build_kernel.sh emulator
# scripts/build_kernel.sh emulator-wifi     see scripts/test_wifi_emulator.sh
# scripts/build_kernel.sh phone [PART...]   parts are files in kernel/parts
#
# Environment: SMP=1 for all four cores, TOUCH=a or b for the panel kind,
# FINAL=1 for an image that also runs without a laptop,
# DEBUG=1 for a kernel that complains about mistakes in drivers, for tests only,
# COLD_USB=1 to start with USB as if there was no cable, for a test,
# RAMDISK for another one than build/maphone-ramdisk.cpio.gz,
# NAME for the output (default: phone, or phone-debug), SOURCE for the kernel tree (default:
# build/linux, made by scripts/setup_kernel.sh).
# Result: build/k/out-KIND/ and build/k/NAME.img
set -eu
cd "$(dirname "$0")/.."
kind=$1; shift
source=${SOURCE:-build/linux}
ramdisk=${RAMDISK:-build/maphone-ramdisk.cpio.gz}
out=out-$kind${SMP:+-smp}${DEBUG:+-debug}
log=build/k/$out.log
needs="$source/Makefile"
[ "$kind" != phone ] || needs="$needs $ramdisk build/stock/boot/dt.dtb
	build/touch-firmware/silead/gsl968-a.fw backup/a30/critical/recovery.bin"
for file in $needs; do
	[ -e "$file" ] || { echo "$file is missing, see docs/build.md"; exit 1; }
done
mkdir -p build/k
if [ "$source" = build/linux ]; then
	# The repository only has the patches. Say so if this build has more.
	ids() { git patch-id --stable | cut -d' ' -f1; }
	[ -z "$(git -C $source status --porcelain -uno)" ] || echo "warning: $source has changes that are not committed"
	[ "$(git -C $source format-patch --stdout "$(git -C kernel/linux rev-parse HEAD)" | ids)" = "$(cat kernel/patches/*.patch | ids)" ] ||
		echo "warning: $source differs from kernel/patches, see docs/build.md"
fi
docker run --rm -v "$PWD:/w" -w "/w/$source" -e KIND="$kind" -e RAMDISK="/w/$ramdisk" -e OUT="/w/build/k/$out" \
	-e PARTS="$*" -e SMP="${SMP:-}" -e DEBUG="${DEBUG:-}" -e TOUCH="${TOUCH:-a}" -e COLD_USB="${COLD_USB:+-DCOLD_USB}" -e FINAL="${FINAL:+loglevel=4}" -e SRC="/w/$source" maphone-kbuild sh -euc '
	mk() { make -s O=$OUT ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf- "$@"; }
	mkdir -p $OUT
	first=; [ $KIND != emulator-wifi ] || first=/w/kernel/emulator.config
	configs="/w/kernel/base.config /w/kernel/alpine.config $first /w/kernel/$KIND.config ${SMP:+/w/kernel/smp.config} ${DEBUG:+/w/kernel/debug.config}"
	mk tinyconfig
	scripts/kconfig/merge_config.sh -m -O $OUT $OUT/.config $configs >$OUT/merge.log
	mk olddefconfig
	grep -h "^CONFIG_" $configs | while read -r want; do
		grep -qxF "$want" $OUT/.config || echo "not set: $want"
	done
	mk -j$(nproc) zImage
	if [ $KIND = phone ]; then
		# launcher, kernel, our device tree; then the stock one for the bootloader
		cd $OUT; rm -f kernel.bin a30.dtb
		end=$(printf "0x%x" $((0x84000000 + $(stat -c %s $RAMDISK))))
		{ cat /w/kernel/blackview-a30.dts; for p in $PARTS; do cat /w/kernel/parts/$p.dtsi; done; } >all.dts
		arm-linux-gnueabihf-cpp -nostdinc -undef -x assembler-with-cpp -DINITRD_END=$end \
			-I$SRC/arch/arm/boot/dts/mediatek -I$SRC/include all.dts >a30.dts
		sed -i "s/TOUCH_KIND/$TOUCH/; s/BUILD_OPTIONS/${FINAL:-loglevel=8 ignore_loglevel maphone.test}/" a30.dts
		dtc -q -I dts -O dtb -o a30.dtb a30.dts
		cat arch/arm/boot/zImage a30.dtb >payload; truncate -s %4096 payload
		digits=$(grep -abo "maphone.reset=00000000" payload | cut -d: -f1)	# exactly one, or the next line fails
		arm-linux-gnueabihf-gcc -nostdlib -static -DWATCHDOG_SECONDS=30 $COLD_USB \
			-DRESET_DIGITS=$((4096 + digits + 14)) \
			-DSTOCK_DTB_OFFSET=$((4096 + $(stat -c %s payload))) \
			-Wl,-Ttext=0 -Wl,--build-id=none -o launcher.elf /w/kernel/launcher.S
		arm-linux-gnueabihf-objcopy -O binary launcher.elf launcher.bin
		truncate -s 4096 launcher.bin
		cat launcher.bin payload /w/build/stock/boot/dt.dtb >kernel.bin
	fi
	echo "zImage $(stat -c %s $OUT/arch/arm/boot/zImage) bytes"
' >"$log" 2>&1 || { tail -20 "$log"; echo "FAILED, see $log"; exit 1; }
grep -E "not set:|warning|zImage" "$log" || true
if [ "$kind" = phone ]; then
	python3 -I - "$out" "${NAME:-phone${DEBUG:+-debug}}" "$*" "$ramdisk" <<'PY'
import sys
sys.path.insert(0, "scripts")
sys.dont_write_bytecode = True
import build_image as b
header, _, _ = b.unpack((b.BACKUP / "recovery.bin").read_bytes())
image = b.pack(header, (b.BUILD / "k" / sys.argv[1] / "kernel.bin").read_bytes(),
               (b.ROOT / sys.argv[4]).read_bytes())
(b.BUILD / "k" / f"{sys.argv[2]}.img").write_bytes(image)
print(f"build/k/{sys.argv[2]}.img: {len(image)} bytes, parts: {sys.argv[3] or 'none'}")
PY
fi
