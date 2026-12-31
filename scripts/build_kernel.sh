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
	if [ '"$name"' = phone ]; then
		# launcher, kernel, our device tree; then the stock one for the bootloader
		cd $out
		end=$(printf "0x%x" $((0x84000000 + $(stat -c %s /w/build/maphone-ramdisk.cpio.gz))))
		dts=/w/build/k/linux-7.4/arch/arm/boot/dts/mediatek
		arm-linux-gnueabihf-cpp -nostdinc -undef -x assembler-with-cpp -DINITRD_END=$end \
			-I$dts -I/w/build/k/linux-7.4/include /w/kernel/blackview-a30.dts a30.dts
		dtc -q -I dts -O dtb -o a30.dtb a30.dts
		cat arch/arm/boot/zImage a30.dtb >payload; truncate -s %4096 payload
		arm-linux-gnueabihf-gcc -nostdlib -static -DWATCHDOG_SECONDS=30 \
			-DSTOCK_DTB_OFFSET=$((4096 + $(stat -c %s payload))) \
			-Wl,-Ttext=0 -Wl,--build-id=none -o launcher.elf /w/kernel/launcher.S
		arm-linux-gnueabihf-objcopy -O binary launcher.elf launcher.bin
		truncate -s 4096 launcher.bin
		cat launcher.bin payload /w/build/stock/boot/dt.dtb >kernel.bin
	fi
	ls -l $out/arch/arm/boot/zImage $out/arch/arm/boot/Image | awk "{print \$5, \$9}"
' 2>&1 | grep -v "Emulate Docker"
if [ "$name" = phone ]; then
	python3 -I - <<'PY'
import sys
sys.path.insert(0, "scripts")
sys.dont_write_bytecode = True
import build_image as b
header, _, _ = b.unpack((b.BACKUP / "recovery.bin").read_bytes())
image = b.pack(header, (b.BUILD / "k/out-phone/kernel.bin").read_bytes(),
               (b.BUILD / "maphone-ramdisk.cpio.gz").read_bytes())
(b.BUILD / "k/phone.img").write_bytes(image)
print(f"build/k/phone.img: {len(image)} bytes")
PY
fi
