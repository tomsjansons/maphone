#!/bin/sh
# Boot build/k/out-emulator with our RAM disk in QEMU and try the shell.
set -eu
cd "$(dirname "$0")/.."
log=build/k/emulator.log
docker run --rm -i -v "$PWD/build:/b:ro" maphone-kbuild sh -s >"$log" 2>&1 <<'IN'
{
	sleep 12
	for c in 'uname -a' 'free -k | head -2' 'mount | head -4' 'ls /dev | wc -l' 'dmesg | grep maphone:' \
		'exit' 'echo still-$((40+2))' 'reboot -f'; do
		echo "$c"; sleep 1.5
	done
} | timeout 60 qemu-system-arm -M virt -cpu cortex-a7 -m 512 -nographic -no-reboot -net none \
	-kernel /b/k/out-emulator/arch/arm/boot/zImage -initrd /b/maphone-ramdisk.cpio.gz \
	-append "console=ttyAMA0 panic=1 maphone.tty=ttyAMA0"
IN
tr -d '\r' <"$log" | grep -a -A100 -E "Booting Linux" || { tail -20 "$log"; exit 1; }
grep -q still-42 "$log" && echo "OK: shell works" || { echo FAIL; exit 1; }
