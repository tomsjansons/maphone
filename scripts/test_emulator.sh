#!/bin/sh
# Boot our RAM disk in an ARM emulator (in a container) and run a few commands.
#
# The emulator can't run the phone's kernel, so this uses Alpine's. It tests our
# startup script, device nodes and shell, but not USB serial or the vibrator.
set -eu
cd "$(dirname "$0")/.."
log=build/emulator.log
docker run --rm -i -v "$PWD/build:/build:ro" docker.io/library/alpine:3.23 sh -s >"$log" 2>&1 <<'IN'
apk add --no-cache -q qemu-system-arm
cd /tmp
apk fetch --no-cache -q --arch armv7 --keys-dir /usr/share/apk/keys/armv7 linux-virt
tar xzf linux-virt-*.apk boot/vmlinuz-virt 2>/dev/null
{
	sleep 25
	for c in 'echo pid1=$(cat /proc/1/comm)' 'ls -l /dev/null /dev/ttyAMA0' 'mount' 'ps | tail -4' \
		'dmesg | grep maphone:' 'exit' 'echo still-$((40+2))' 'reboot -f'; do
		echo "$c"; sleep 2
	done
} | timeout 90 qemu-system-arm -M virt -cpu cortex-a7 -smp 4 -m 512 -nographic -no-reboot \
	-kernel boot/vmlinuz-virt -initrd /build/maphone-ramdisk.cpio.gz \
	-append "console=ttyAMA0 panic=1 maphone.tty=ttyAMA0"
IN
for want in 'pid1=init' 'maphone: started' 'maphone: shell on ttyAMA0' 'still-42' 'Restarting system'; do
	grep -q "$want" "$log" || { echo "FAIL: '$want' not in $log"; exit 1; }
done
if grep -q 'Kernel panic' "$log"; then echo "FAIL: kernel panic, see $log"; exit 1; fi
echo "OK: booted, shell works and comes back after exit"
