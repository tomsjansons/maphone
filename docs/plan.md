# Plan

Goal: boot our own system on the phone and get a shell over USB. After that,
draw on the screen, then touch, then Wi-Fi.

## 1. Back up (changes nothing on the phone)
Commands: [backup.md](backup.md).

- [x] Install mtkclient and confirm its source supports MT6580
- [ ] User adds the udev rule (sudo)
- [ ] Start mtkclient, then plug in the powered-off phone with no buttons held
- [ ] Check the partition table against [device.md](device.md)
- [ ] Dump everything except `userdata` and `cache` (about 2.6 GB) to `backup/`,
      including both `preloader` areas
- [ ] Read `boot`, `recovery`, `lk`, `nvram`, `nvdata`, `protect1`, `protect2`,
      `proinfo`, `seccfg` and both `preloader` areas twice
- [ ] Run `scripts/verify_backup.py`, which checks sizes and compares hashes
- [ ] Copy the backup somewhere other than this laptop

## 2. Build the first image (laptop only)
- [ ] Unpack `boot.img` and `recovery.img`; note kernel, addresses and cmdline
- [ ] Build or download a static ARMv7 BusyBox
- [ ] Write `init`: mount proc, sysfs and tmpfs, create device nodes, enable USB
      serial, start a shell on `ttyGS0`
- [ ] Repack with the stock kernel; must fit in 16 MB
- [ ] Optionally try BusyBox under Android first, from `/data/local/tmp`

## 3. Unlock (wipes userdata)
- [ ] User checks they still know the Google account password, in case Android
      asks for it after the wipe
- [ ] Turn on OEM unlocking in Developer options
- [ ] `fastboot flashing unlock`, confirmed on the phone

## 4. First boot
- [ ] Try `fastboot boot` first, which leaves flash alone. May not be supported
- [ ] Otherwise flash `recovery` only, then boot into recovery
- [ ] Connect from the laptop, probably on `/dev/ttyACM0`

## Later
- [ ] Draw to `fb0`, read touch events
- [ ] Bigger root filesystem on `userdata`
- [ ] Wi-Fi using the vendor firmware
- [ ] Build our own 3.18 kernel, or try mainline

## Open questions
- Does mtkclient work with this phone? Its source supports the chip, and the
  no-button mode should do, but neither is tried yet.
- Does the phone only accept signed helper programs (`sbc`)? mtkclient prints
  this on connecting.
- Does Blackview's bootloader accept `fastboot boot`?
- Does the stock kernel's Android USB driver give us serial without Android's
  own setup steps?
- Will the watchdog reboot the phone if our `init` ignores it?
- How bad is the flash damage outside `userdata`?
