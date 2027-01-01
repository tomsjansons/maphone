#!/bin/sh
# Put Mesa and two test programs into the phone's memory, to try the graphics chip.
# Nothing is written to flash; a restart removes it all. See docs/gpu.md
#
# scripts/gpu_test.sh
#
# Afterwards, on the phone:
# gpu gputest [SECONDS]             draw into memory and check every pixel
# gpu kmscube -D /dev/dri/card0     a turning cube on the screen, Ctrl+C ends it
set -eu
cd "$(dirname "$0")/.."
python=tools/venv/bin/python
[ -x $python ] || python=${PYTHON:?"is not set and tools/venv is missing, see docs/backup.md"}
root=build/gpu-root
own=build/gpu-own
mkdir -p $root build/gpu-headers $own/usr/bin
# The image brings the keys that apk checks every package with.
alpine=docker.io/library/alpine@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2
packages="kmscube mesa-dri-gallium mesa-egl mesa-gles mesa-gbm"

if [ ! -e build/gpu-root.done ]; then
	docker run --rm -v "$PWD/$root:/phone" -v "$PWD/build/gpu-headers:/headers" $alpine sh -euc '
		cd /tmp
		for part in main community; do echo https://dl-cdn.alpinelinux.org/alpine/v3.23/$part; done >list
		set -- --arch armv7 --keys-dir /usr/share/apk/keys/armv7 --repositories-file /tmp/list
		apk add "$@" --root /phone --initdb --no-scripts '"$packages"'
		apk fetch "$@" --root /phone mesa-dev
		tar -xzf mesa-dev-*.apk -C /headers usr/include'
	touch build/gpu-root.done
fi
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -O2 -s -Wall -Wextra -Ibuild/gpu-headers/usr/include \
	-o $own/usr/bin/gputest src/gputest.c $root/usr/lib/libEGL.so.1 $root/usr/lib/libGLESv2.so.2
tar --owner=0 --group=0 --exclude=./lib/apk --exclude=./var --exclude=./dev -c -C $root . -C "$PWD/$own" usr | gzip -1 >build/gpu-root.tar.gz
$python scripts/push_to_phone.py build/gpu-root.tar.gz /tmp/gpu.tar.gz
# "gpu" runs a program with those files in place of ours
cat >build/gpu-setup <<'EOF'
set -e
mkdir -p /tmp/gpu
tar -xzf /tmp/gpu.tar.gz -C /tmp/gpu
rm /tmp/gpu.tar.gz
for d in dev proc sys; do
	mkdir -p /tmp/gpu/$d
	mountpoint -q /tmp/gpu/$d || mount -o bind /$d /tmp/gpu/$d
done
printf '#!/bin/sh\nPATH=/usr/bin:/bin exec chroot /tmp/gpu "$@"\n' >/bin/gpu
chmod 755 /bin/gpu
EOF
$python scripts/push_to_phone.py build/gpu-setup /tmp/gpu-setup
$python scripts/run_on_phone.py 'sh /tmp/gpu-setup'
echo "ready: run 'gpu gputest' or 'gpu kmscube' on the phone"
