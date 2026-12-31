# Plan

Goal: boot our own system on the phone and get a shell over USB. After that,
draw on the screen, then touch, then Wi-Fi.

## 1. Back up (changes nothing on the phone)
Commands: [backup.md](backup.md).

- [x] Install mtkclient and confirm its source supports MT6580
- [x] User adds the udev rule (sudo)
- [x] Start mtkclient, then plug in the powered-off phone with no buttons held
- [x] Check the partition table against [device.md](device.md)
- [x] Dump everything except `userdata` and `cache` (about 2.6 GB) to `backup/`,
      including both `preloader` areas
- [x] Read `boot`, `recovery`, `lk`, `nvram`, `nvdata`, `protect1`, `protect2`,
      `proinfo`, `seccfg` and both `preloader` areas twice
- [x] Run `scripts/verify_backup.py`, which checks sizes and compares hashes
- [x] Copy the backup somewhere other than this laptop (`devinator-share/maphone`)

## 2. Build the first image (laptop only)
Build with `scripts/build_image.py`, test with `scripts/test_emulator.sh`. Our
files are in `rootfs/`.

- [x] Unpack `boot.img` and `recovery.img`; note kernel, addresses and cmdline
- [x] Build or download a static ARMv7 BusyBox
- [x] Write `init`: mount proc, sysfs and tmpfs, create device nodes, enable USB
      serial, start a shell on `ttyGS0`
- [x] Repack with the stock kernel; must fit in 16 MB (it is 6.6 MB)
- [x] Boot the RAM disk in an emulator, with a different kernel
- [x] Optionally try BusyBox under Android first, from `/data/local/tmp`

## 3. Unlock (wipes userdata)
- [x] User checks they still know the Google account password, in case Android
      asks for it after the wipe
- [x] Turn on OEM unlocking in Developer options
- [x] `fastboot flashing unlock`, confirmed on the phone

## 4. First boot
- [x] Try `fastboot boot` first, which leaves flash alone. Doesn't work here: even
      the stock recovery image restarts the phone after 7 seconds
- [x] Flash `recovery` only, then go straight there with `fastboot oem
      reboot-recovery`. Don't start Android in between, see
      [device.md](device.md#getting-into-each-mode)
- [x] Connect from the laptop on `/dev/ttyACM0`, see [device.md](device.md#our-system)

One buzz means our `init` started; two more mean USB serial is on. To go back,
flash `backup/a30/critical/recovery.bin` to `recovery`.

## Later
- [x] Draw to `fb0`, read touch events (`src/tap.c`)
- [ ] Bigger root filesystem on `userdata`
- [ ] Wi-Fi using the vendor firmware
- [ ] A current kernel, built small, see [new-kernel.md](new-kernel.md)

## Open questions
- Does `reboot -f` go to Android or back to our system?
- How do we keep Android from restoring the stock recovery?
- How bad is the flash damage outside `userdata`?
