# Build it from a fresh clone

Run everything from the repository's top folder. Nothing here touches the phone until
the last step.

You need git, `docker` (Podman's stand-in for it works too), Python 3 and about 6 GB of
disk. For the drawing program also `zig` (we use 0.17.1).

## 1. Linux and the compiler, once

```sh
scripts/setup_kernel.sh
```

This makes:

| | |
|---|---|
| `kernel/linux` | Linux 7.4 as a git submodule, commit `87b69755cfd30f028f8f8822a7f1ea88036f7d88` (tag `v7.4`). Leave it as it is |
| `build/linux` | A second checkout of the same commit with `kernel/patches` applied. The kernel is built from here |
| `maphone-kbuild` | Container image from `kernel/Containerfile`: Debian 13, GCC 14.2, binutils 2.44, dtc 1.7.2, QEMU 10 |

Don't download the submodule with a plain `git submodule update`: git would skip it, as
`.gitmodules` tells it to. Forced without `--depth 1`, it fetches all of Linux's history.

## 2. Files from the phone, once
These are not ours to publish, so they are not in the repository. They come from the
backup described in [backup.md](backup.md); only `backup/a30/critical/recovery.bin` is
needed.

```sh
python3 scripts/extract_stock.py
python3 -I scripts/extract_touch.py build/stock/vmlinux.raw build/touch-firmware
```

The first takes the stock kernel and its device tree out of `recovery.bin`. The second
takes the touch controller's firmware out of that kernel, and refuses any other kernel
version.

## 3. The RAM disk
Again after changing `rootfs/` or `src/`.

```sh
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/tap src/tap.c
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/usb_login src/usb_login.c
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/sound src/sound.c
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/held src/held.c
scripts/build_wpa.sh
python3 scripts/build_image.py
```

The fifth downloads and builds what Wi-Fi needs to log in, in under a minute. Wi-Fi also needs the
phone's firmware and calibration:

```sh
python3 -I scripts/extract_wifi.py backup/a30/full build/wifi-firmware
```

`build_image.py` puts them into the image if they are there. **Such an image holds the phone's MAC address,
so don't share it.** Without them everything else works, and `wifi` says that there is no Wi-Fi.

Without `build/tap` the system still works, but nothing draws on the screen.
Without `build/usb_login` there is no login over the network, and without `build/sound`
no program to play and record with. Without `build/held` Volume Down can't leave out Alpine.
`build_image.py` downloads
BusyBox and a C library for its network servers, checks their hashes, and writes
`build/maphone-ramdisk.cpio.gz`. It also makes `build/maphone-recovery.img`, our system
on the stock kernel.

## 4. The kernel
Again after changing `kernel/` or the RAM disk.

```sh
NAME=final SMP=1 FINAL=1 scripts/build_kernel.sh phone clocks pinctrl pmic emmc userdata sdcard backlight display torch touch thermal sensors smp cpufreq gpu sound radio
```

The result is `build/k/final.img`, about 5 MB, or 6 MB with the Wi-Fi firmware. The words after `phone` are files in
`kernel/parts`, so a driver can be left out while looking for a fault. Without `userdata` the
phone's storage is read only. Leave out
`FINAL=1` for a test build, which restarts by itself after a minute unless the laptop
reaches it. The other settings are at the top of `scripts/build_kernel.sh`.

`DEBUG=1` makes a kernel that complains about mistakes in drivers: `WARN_ON()` is silent in the normal one, locks taken
in a dangerous order and memory used after it was freed are found, and `/sys/kernel/debug` exists. It is larger and slower. The
result is `build/k/phone-debug.img` if `NAME` isn't given. Use it while writing a
driver, and the normal one to measure current or speed.

To try the kernel without the phone:

```sh
scripts/build_kernel.sh emulator
scripts/test_kernel_emulator.sh
```

That checks the kernel, `init` and the shell, but none of the phone's drivers. Storage has its own
tests, see [below](#changing-things). The command `wifi`, and that
nobody in a Wi-Fi reaches the phone, has one with simulated Wi-Fi cards:

```sh
scripts/build_kernel.sh emulator-wifi
scripts/test_wifi_emulator.sh
```

After changing a `core.sh` in `rootfs/lib`, throw random input at it: `scripts/fuzz_shell_cores.py`.

## 5. Put it on the phone
**This writes to the phone's `recovery` partition.** It needs the unlocked bootloader
and verified backup from [plan.md](plan.md), `fastboot` in
`~/Android/Sdk/platform-tools`, and the Python packages in `tools/venv` from
[backup.md](backup.md#once-laptop-setup).

```sh
tools/venv/bin/python scripts/try_kernel.py build/k/final.img
```

This also sets the phone's clock. To set it at another time, run `scripts/set_clock.py`
the same way.

## 6. Alpine, once
Puts Alpine Linux on `userdata`, next to the files in `/root`. What it is for and how to use it:
[device.md](device.md#alpine).

```sh
tools/venv/bin/python scripts/install_alpine.py
```

`userdata` must be formatted for us (`storage format userdata` on the phone, **which wipes it**). `--again` begins anew and
**deletes what was installed in Alpine**.

**Where the hash comes from.** For another version, change `rootfs/lib/alpine/release` after checking it like this. The key's
fingerprint must be `0482 D840 22F5 2DF1 C4E7 CD43 293A CD09 07D9 495A`, as on <https://alpinelinux.org/downloads/>:

```sh
f=alpine-minirootfs-3.25.1-armv7.tar.gz
curl -O https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/armv7/$f -O https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/armv7/$f.asc
curl https://alpinelinux.org/keys/ncopa.asc | gpg --import
gpg --verify $f.asc $f && sha256sum $f
```

# Changing things

**A patch.** Commit the change in `build/linux`, then write all patches again:

```sh
rm kernel/patches/*.patch
git -C build/linux format-patch --zero-commit -N --no-signature --abbrev=7 -o "$PWD/kernel/patches" 87b69755cfd3
```

`scripts/setup_kernel.sh` compares `build/linux` with `kernel/patches` and says so if
they differ. It never throws away your work. Never commit our patches inside
`kernel/linux`: other clones could not download that commit.

**Storage.** Run both tests after any change to `drivers/mmc`, `block`, or `rootfs/bin/storage`.
Neither touches the phone. What they protect is in
[device.md](device.md#what-keeps-the-rest-of-the-chip-safe).

```sh
scripts/test_guard.sh

scripts/build_qemu.sh
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/mmcraw src/mmcraw.c
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/blkpg src/blkpg.c
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -O2 -s -Wall -Wextra -o build/fill src/fill.c
scripts/build_kernel.sh emulator
scripts/test_storage_emulator.py
```

The first tries the rules for what may be written, and takes 20 seconds. The second runs the real
driver against a storage chip made up in QEMU (`emulator/`), with restarts, power cuts
and lost commands, and looks at everything that reached the chip. It needs
`backup/a30/full/gpt.bin` from the backup.

For the phone there are two parts to use in place of `userdata`: `userdata-log` writes nothing and
shows in `dmesg` what would have been written, and `userdata-test` also takes raw commands from
`src/mmcraw.c`. Neither belongs in a finished image. `mmcraw /dev/mmcblk0 about` only reads: it shows
what the chip says about its cache, write protection and wear. Never send command 0 on the phone: it
resets the chip behind the kernel's back.

On the phone itself, each described at its top:

| | |
|---|---|
| `scripts/hash_storage.py` | Hashes everything but `userdata`, and compares it with the backup and an earlier run. Only reads |
| `src/fill.c` | **Wipes `userdata`**: fills it with a pattern and reads it back |
| `scripts/test_storage_phone.py` | Restarts the phone many times while it writes, cleanly or by the watchdog, and checks its files |

**Alpine, and starting after a crash.** Run these after changing `rootfs/bin/alpine`, `startup`, `storage`, `reboot` or their
folders in `rootfs/lib`. They use the same made-up phone as the storage tests, so build that first. In it,
Alpine is installed, damaged, stopped, cut off while `apk` works, and crashes the kernel at each start:

```sh
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -Wall -Wextra -o build/sandbox_test src/sandbox_test.c
scripts/test_alpine_emulator.py
```

On the phone:

| | |
|---|---|
| `src/sandbox_test.c` | Shows that Landlock, seccomp, limits on memory, processes and processor time, and namespaces really hold |
| `scripts/test_alpine_phone.py starts 10` | Restarts again and again, with times |
| `scripts/test_alpine_phone.py apk 5` | The watchdog ends the phone while `apk` works. Run `scripts/share_internet.py` meanwhile |

An image that crashes each time it mounts `userdata`, to see that the phone comes back with a shell. `--leave`, as
`try_kernel.py` would otherwise catch the first crash:

```sh
scripts/test_alpine_emulator.py --ramdisk 4     # seconds after mounting. Without a number: at once
NAME=crash RAMDISK=build/crash-ramdisk.cpio.gz SMP=1 scripts/build_kernel.sh phone ...   # parts as above
tools/venv/bin/python scripts/try_kernel.py build/k/crash.img --leave
```

**The memory test.** Fills all memory a program can get, on four cores, in about a minute,
and stops at 80 °C. It lists the addresses it used; the gaps are in use by others. The log
is complete when the test is over.

```sh
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -O2 -s -Wall -Wextra -o build/memtest src/memtest.c
tools/venv/bin/python scripts/push_to_phone.py build/memtest /tmp/memtest
tools/venv/bin/python scripts/run_on_phone.py '/tmp/memtest >/tmp/memtest.log 2>&1 &'
tools/venv/bin/python scripts/run_on_phone.py 'cat /tmp/memtest.log'
```

**The graphics chip.** See [gpu.md](gpu.md).

**Sound.** See [sound.md](sound.md).

**Wi-Fi and the other radios.** See [radio.md](radio.md).

**The processor's speed.** Counts how fast one core really runs, here core 2, against the
13 MHz timer. It shows 0.13% too little.

```sh
zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -O2 -s -Wall -Wextra -o build/cpuspeed src/cpuspeed.c
tools/venv/bin/python scripts/push_to_phone.py build/cpuspeed /tmp/cpuspeed
tools/venv/bin/python scripts/run_on_phone.py '/tmp/cpuspeed 2'
```

**The Linux version.** Shown here for a made-up `v7.5`:

```sh
git -C kernel/linux fetch --depth 1 origin tag v7.5
git -C kernel/linux checkout v7.5
git add kernel/linux
git -C kernel/linux worktree remove --force "$PWD/build/linux"
scripts/setup_kernel.sh
```

If a patch no longer applies, it stops there. Finish with `git am` in `build/linux`,
write the patches again as above from the new commit, and update the commit in this
file.

# How we know the pin is right
Checked on 2027-01-01:

- `v7.4` is this commit on git.kernel.org (Linus's and the stable repository) and on
  both of their GitHub copies.
- The first builds used `linux-7.4.tar.xz` from kernel.org. The pinned commit has the
  same files, plus one documentation file our import had missed.
- The steps above, run in a fresh clone, gave the same RAM disk, configuration, device
  tree and launcher as the image running on the phone. The uncompressed kernels differ
  only in the build date, build number, container name and the checksum over those.
