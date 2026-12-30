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
- [ ] Try `fastboot boot` first, which leaves flash alone. First try restarted the
      phone; next, send the stock recovery image the same way as a comparison
- [ ] Otherwise flash `recovery` only, then boot into recovery
- [ ] Connect from the laptop, probably on `/dev/ttyACM0`. Needs a udev rule for
      the serial port, and `tools/venv/bin/pyserial-miniterm` works as a terminal

One buzz means our `init` started; two more mean USB serial is on. To go back,
flash `backup/a30/critical/recovery.bin` to `recovery`.

## Later
- [ ] Draw to `fb0`, read touch events
- [ ] Bigger root filesystem on `userdata`
- [ ] Wi-Fi using the vendor firmware
- [ ] Build our own 3.18 kernel, or try mainline

## Open questions
- Does `fastboot boot` really work here? The bootloader accepts the image and has
  the code for it, but our first try ended in a restart after about 7 seconds.
- Does USB serial work from our `init`? The kernel has the driver and MediaTek's
  factory mode uses it the same way, but we have not run it.
- Does the watchdog leave us alone? The kernel has its own feeder
  (`MTK_WD_KICKER`), so it should.
- How bad is the flash damage outside `userdata`?
