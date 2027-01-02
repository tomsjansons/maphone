# Log

## 2026-12-31
- The phone did not appear through the USB hub. It did when connected on another
  port, at 00:22, as `0e8d:201c`.
- Identified it as a Blackview A30 from 2018, not a 15-year-old phone.
- User recalled the PIN and authorised the laptop for adb.
- Collected the inventory in `device-info/`.
- Google account removal failed because Play services kept crashing. Traced to
  damaged files on flash (see [device.md](device.md)).
- Tried to rebuild compiled code for Play services and Gboard with
  `cmd package compile -m verify -f`. Both failed. Force-stopped both apps and
  cleared the crash log. No other changes were made to the phone.
- Decided to leave the Google account in place. The lock only affects Android's
  setup, and the user has the PIN.
- User confirmed there is nothing on the phone worth saving.

### Backup preparation, laptop only
- Cloned mtkclient 2.1.4 (`f591dcff`) to `tools/mtkclient` and installed its locked
  packages in `tools/venv`. Its Linux setup is only packages, groups and udev
  rules; none of its setup commands were run.
- Confirmed from its source that MT6580 is supported and that no button should be
  needed (see [device.md](device.md#download-modes)).
- The laptop needs one udev rule. Android's adb mode already has access through
  systemd, but nothing matches the download modes. `libusb` and `cdc_acm` are
  present, and ModemManager, which can interfere, is not installed.
- Wrote [backup.md](backup.md) and `scripts/verify_backup.py`. Ran the exact dump
  commands through mtkclient's command code against a fake flash image, with USB
  replaced. The verifier passed the good copy and caught a changed byte, a short
  file and a missing file.
- mtkclient has not been connected to the phone, and nothing was written to it.

### Backup done
- User added the udev rule, powered the phone off and plugged it in with no
  buttons. mtkclient connected in preloader mode.
- Dumped every partition except `userdata` and `cache` to `backup/a30` (2.6 GB),
  plus a separate first read of the critical partitions. Only read commands ran.
- `scripts/verify_backup.py` passed: 38 files, sizes match the partition table,
  and all 11 critical areas were the same in both reads.
- `e2fsck -fn` on the `system` and `vendor` dumps found only unset bitmap padding.
  That checks filesystem structure, not file contents.
- Still to do: copy `backup/a30` off this laptop.

### First image built, laptop only
- Unpacked `boot` and `recovery` and found MediaTek's USB serial recipe in the
  `vendor` dump (see [device.md](device.md)).
- Wrote `rootfs/` and `scripts/build_image.py`. BusyBox 1.37.0 is Alpine's static
  ARMv7 build, pinned by hash. `--check` repacks the stock images and gets the same
  bytes up to their signature.
- `rootfs/init` marks the flash read-only at startup and mounts nothing from it.
- `scripts/test_emulator.sh` passed: the RAM disk boots, gives a shell and
  restarts it after `exit`. It used Alpine's kernel, so USB serial, the vibrator
  and the phone's own kernel are untested.
- The image is `build/maphone-recovery.img`. It has not been put on the phone.

### Unlock and first boot attempt
- The backup copy on `devinator-share` is complete: all 44 files were downloaded
  again and matched.
- Ran our BusyBox from `/data/local/tmp` under Android. It works on the phone's
  kernel, and the USB serial and vibrator paths our `init` uses exist. RNDIS and
  EEM (USB networking) are there too.
- Unlocked the bootloader with the user's go-ahead, confirmed on the phone. This
  wiped userdata.
- `fastboot boot build/maphone-recovery.img` (writes nothing to flash) was
  accepted, but the phone restarted about 7 seconds later and went on to Android's
  first start. Cause not known yet. `recovery` still holds the stock image.

### Fastboot without buttons, and the comparison test
- The boot menu buttons did not work for the user. Wrote
  `scripts/enter_fastboot.py`, which asks the preloader for fastboot over USB. It
  worked first time.
- `fastboot boot` with the stock recovery image restarted the phone after 7 seconds,
  the same as ours. So `fastboot boot` is broken here, and our image is still
  untested. Android starts normally afterwards.

### First boot of our own system
- With the user's go-ahead, flashed `build/maphone-recovery.img` to `recovery` and
  ran `fastboot oem reboot-recovery`. This is the first write to flash by us.
- It booted on the first real try: three buzzes, then a root shell over USB serial
  16 seconds after the restart command.
- Still up when last checked, 90 seconds in, with the kernel feeding the watchdog.
- Wrote `scripts/run_on_phone.py` to run commands from the laptop.

### Tap to draw a circle
- Merged `backup-prep` into `main` and pushed. New work is on the `draw` branch.
- Wrote `src/tap.c`, which draws a circle at each tap, and
  `scripts/push_to_phone.py`, which sends files into the phone's RAM. No flash write.
- The user confirmed it: one circle per tap, with the right colours and positions.
- The volume buttons seemed dead at first, and the kernel had counted no signal from
  either. In a later recorded test, all 12 presses cleared the screen (6 up, 6
  down). Nothing was changed in between, and the cause of the first misses is
  unknown. If it comes back, check the `mtk-kpd` and `pmic-eint` counts in
  `/proc/interrupts`.

### Kernel research
- Looked for A30 kernel source and checked what Linux 7.4 has for MT6580. Wrote the
  plan in [new-kernel.md](new-kernel.md). Nothing built yet.
- Drafted an email asking Blackview for the source. The user sends it.

### Hands-free kernel testing, in progress
- Restarting our system into fastboot works with no button presses, in 3 seconds.
- Wrote `kernel/launcher.S`, which arms the hardware watchdog before the kernel
  starts, and `scripts/try_kernel.py`, which flashes, starts and watches an image.
- Flashed an image that freezes on purpose. The watchdog restarted the phone after
  10 seconds, but the script missed the catch and the phone went on to Android,
  which needs the user to get out of.
- With the user's go-ahead, wrote `boot-recovery` to the start of `para`. The run was
  interrupted, so the write is unconfirmed. Undo by flashing
  `backup/a30/full/para.bin`.
- It did not help. Disassembling `lk` showed why: after a watchdog restart it
  assumes a crash and skips every start mode check (see
  [device.md](device.md#getting-into-each-mode)).
- New approach in `scripts/preloader.py`: after a crash, save the RAM log over USB,
  then ask for a software restart. Tested only against a simulated phone so far.

### Linux 7.4 on the phone
- Linux 7.4 boots to our `init` and shows up as a USB serial port. On the way: the
  bootloader leaves a timer interrupt pending, MediaTek timer 6 must run for the
  processor's timer to count, and the USB clocks need switching on.
  `kernel/launcher.S` does all three.
- After a crash, `scripts/try_kernel.py` reads the kernel's messages out of RAM and
  restarts the phone cleanly. No buttons needed.
- An early build left the phone alive but unreachable: no `/dev/ttyGS0`, and a
  watchdog that was always fed. Fixed in later builds. The phone needs one restart by
  hand to get out of it.
- With the user asleep, wrote drivers with four subagents: clocks and SMP, pins and
  Volume Up, power chip with charging, eMMC (read only), I2C and touch. They compile
  and passed emulator tests with imitation hardware. None has run on the phone yet.

### All drivers running on Linux 7.4
- Overnight the battery ran flat, since the stuck build did not charge it. That freed
  the phone. Fastboot then refused to flash, so `scripts/charge_from_laptop.py`
  charged it to 3.7 V through mtkclient's helper. Two hours were lost to a script that
  repeated a request the preloader refuses.
- Tested the drivers one stage at a time. Clocks, pins, power chip, charging, storage,
  touch start-up and all four cores worked on the first try.
- USB lost 512 bytes whenever the phone was busy. The cause is in mainline:
  `musb_ep_restart()` flushes a packet that arrived early. Fixed in patch 17.
- 13 minutes of running, one minute of full load on four cores, and a check of the
  `vendor` partition during that load showed no errors.
- The finished image is on the phone. `para` was read back and holds the note; an
  ordinary restart comes back to our system in 15 seconds.
- Waiting for the user: touch, buttons, screen, backlight and vibrator.

### First tap on Linux 7.4
- The user tapped once and got one circle. Their photo showed three faults:
  - Red and blue were swapped: the screen memory is `a8r8g8b8`, not `a8b8g8r8`.
  - "Orange State" covered our text. The display chip (OVL, `0x14007000`) stacks three
    pictures: ours, then two from the bootloader at `0xbf764000` and `0xbfdab0c0`. The
    launcher now turns those two off, between two frames; doing it in the middle of a
    frame stops the display until a restart.
  - The text console drew over the circles. `src/tap.c` now switches it off. Its
    messages are still in `/dev/vcs1`.
- Checked by reading the display chip: 60 frames a second, only our picture shown.
- The I/O errors for `mmcblk0boot0` and `boot1` at start are our write protection:
  reading those areas needs a switch command that it refuses.
- The user pointed a USB webcam (`/dev/video2`, "GC21 Video") at the phone. Pictures of
  it confirm the colours, no leftover text, and the backlight at 40, 400 and 1023.
  With a fixed short exposure (`v4l2-ctl -c auto_exposure=1 -c exposure_time_absolute=100`)
  the reflections disappear; set `auto_exposure=3` afterwards.
- Ten taps were recorded and match the circles. No volume press was recorded yet.

## 2027-01-01
- Prepared the repository for going public: rewrote its history to remove a board
  serial number and a mobile network code from `device-info/getprop.txt`, and added the
  GPL-2.0 licence. Commit hashes from before this date no longer match.

### Building from a fresh clone, laptop only
- Linux 7.4 is now a submodule, `kernel/linux`, pinned to the `v7.4` commit. It replaces
  the unpacked tarball in `build/k/linux-7.4` and the worktree `build/k/wt/all`.
- Wrote `scripts/setup_kernel.sh` and `scripts/extract_stock.py` for the steps that had
  been done by hand, and wrote down how `build/tap` is compiled. All steps are in
  [build.md](build.md).
- Ran them in a fresh clone. The kernel passed the emulator test and matches the one on
  the phone except for its build date and the like. The new image was not put on the phone.

### Buttons on Linux 7.4
- The user pressed each button three times. `/proc/interrupts` counted exactly two
  signals per press (down and up), also for long presses.
- A recording of `/dev/input/event0` and `event1` during four more presses gave the right
  codes in the right order: Volume Up 115, Volume Down 114, Power 116 twice.
- The user confirmed that the volume button clears the circles. Nothing reacts to Power
  yet.

### Processor temperature on Linux 7.4
- Extended mainline's `auxadc_thermal.c`; `mtk-efuse` reads the calibration. The ADC
  driver (`mt6577_auxadc.c`) is not needed, as the thermal controller runs the ADC itself.
- Ran the stock kernel's own conversion functions in an emulator and compared them with
  ours over 0 to 130 °C: at most 0.18 °C apart with this phone's fuses, 0.26 °C with 25
  random sets. Mainline's formula for the sister chips would be up to 3 °C off, so MT6580
  got its own variant.
- Closed the three ADC clock gates in turn. Only bit 30 matters, so they are no longer
  chained.
- Load test, `sha256sum` on four cores, USB charging:

  | | Processor | Battery |
  |---|---|---|
  | Idle | 37.2 °C | 30.3 °C |
  | 2 seconds into the load | 44.3 °C | 30.3 °C |
  | After 90 seconds | 49.8 °C | 31.8 °C |
  | 8 seconds after it stopped | 40.5 °C | 31.8 °C |
  | After another 97 seconds | 38.0 °C | 30.7 °C |

- Tested the stop with test builds, USB plugged in:
  - Limit lowered to 45 °C, real load: at 45.1 °C the kernel ran BusyBox's `poweroff`.
    Our system was back 19 seconds after USB went away.
  - Imitated temperature: 99 °C does nothing. At 100 °C, with a `poweroff` command that
    does nothing, the kernel switched off by itself after 10 seconds. With a missing
    command it did so at once.
  - The power chip stays on while USB is plugged in, so the kernel restarts the phone.
- The kernel runs `/sbin/poweroff`, which our system lacked. `/sbin` now points to `/bin`.
- One of these test builds restarted a second time, because nobody created `/tmp/keep`
  after the first restart, and Android started. Got out of it from the laptop, see
  [device.md](device.md#getting-into-each-mode).
- Final code: 24,756 readings in 5 minutes, half of them under load and while reading
  `vendor`, went from 36.7 to 48.6 °C. None was wrong and no step was over 1.9 °C. Four
  cores, touch, buttons, charging and storage started as before.
- The finished image is on the phone. An ordinary restart comes back to it.

### Clock on Linux 7.4
- Extended mainline's `rtc-mt6397.c`. Unchanged it would have stored 2027 as year 127,
  which Android reads as 2095 and throws away. Ours counts from 1968 like the preloader,
  `lk` and the stock kernel, checked in all three.
- Before we first set it, the clock said 2018-01-02 06:00, so it had been reset about 30
  hours earlier.
- The kernel sets the system's time 0.16 seconds after it starts, to within half a second.
  `scripts/set_clock.py` gets both clocks to within 0.03 seconds of the laptop.
- Drift against the laptop: less than 0.5 milliseconds in 4 minutes, with three watchdog
  restarts in between. So at most about 2 seconds in 10 days; a longer test would tell more.
- The alarm came on time in every try. It clears a bit that the vendor's driver puts back, so
  ours does too. Checked before and after in the registers.
- Setting the time and the alarm left the neighbouring registers alone.
- Twice the clock was back at 2018-01-01 after reading RAM through mtkclient's helper.
  Without the helper it never was, after ordinary or watchdog restarts. The first time also
  wiped Android's stored battery level, 79 %.

### Back to our system after a crash
- Looked at using the recovery flag in the clock, as the notes from the first drivers
  suggested. It can't work alone: after a watchdog restart `lk` never reads it.
- `lk` skips the crash handling if the kernel has already saved a dump, which it sees from
  four bytes at `0x83ff0000`. `kernel/launcher.S` now writes them.
- First checked that the bytes survive a watchdog restart, by reading the RAM. Then let the
  watchdog restart the phone six times with nobody catching it: it came back to our
  system each time, about 16 seconds later. Before, this ended in Android.
- The finished image is on the phone. The last of those six was on it.
- Put an image on the phone whose `init` exits at once. `scripts/try_kernel.py` caught the
  first crash. Then left it crashing: eight restarts in two and a half minutes, 20 seconds
  apart, never into Android. `try_kernel.py` caught it at the next one and put the finished
  image back.

### Network over USB on Linux 7.4
- Added a network card next to the serial port in the same USB device, a DHCP server and a
  login over telnet. Addresses and use are in [device.md](device.md#network-over-usb).
- Measured with 48 or 64 MB, TCP, in MB/s. "Two packets" is room for two packets on the
  OUT endpoints:

  | | To phone | From phone | Ping |
  |---|---|---|---|
  | NCM, processor copies | 3.5 | 7.6 | 1.9 ms |
  | ECM, processor copies | 3.8 | 6.0 | 0.2 ms |
  | NCM, DMA | 3.5 | 14.7 | 1.9 ms |
  | NCM, DMA, two packets | 22.1 | 15.3 | 1.8 ms |
  | ECM, DMA, two packets | 21.4 | 6.1 | 0.2 ms |

  Chose NCM. It also leaves the serial port faster while the network is busy. Its slower
  ping comes from waiting to collect small packets.
- With room for one packet the laptop sent about one per 125 microseconds, whoever did the
  copying. The vendor's driver has room for two as well. The controller reports 8 KB for
  packets, which is now almost full.
- DMA had a fault: one empty packet from the laptop stopped the serial port's input for
  good. Tested by sending some; the login over the network was the way back in. Fixed in
  patch 25. Nothing on the laptop is known to send them.
- Final image: 64 MB each way and then 100 MB both ways at once (19 and 12 MB/s), with
  200 KB each way over serial at the same time. All checksums equal. The serial shell
  answered within 4 milliseconds during transfers. 2500 pings during a two-way transfer,
  none lost (that one on the test build).
- Reset the USB device five times in the middle of a transfer: serial and network came back
  each time. The laptop has its address about half a second after the phone appears.
- Login, tested with a second USB network card in place of Wi-Fi: refused there, while an
  ordinary server on the same address answered. Also refused for connections with the
  laptop's Wi-Fi address as sender. The first version let those through: `SO_DONTROUTE`
  does nothing once a socket is bound to an interface.
- Asked for more network cards than there are endpoints: USB refused, and serial alone came
  up as intended.
- `scripts/push_to_phone.py`: 50 MB in 6 seconds over the network. Its serial way got stuck
  above about 480 KB, because the shell answers each line with a prompt that nobody read.
  Fixed, 5 MB works. It also no longer stops waiting while the phone is still unpacking.
- The kernel grew by 366 KB to 1678 KB, and the RAM disk by 439 KB to 1067 KB, mostly the C
  library that BusyBox's DHCP and telnet servers need.
- The laptop's internet kept working, on the same route and DNS server. Its Wi-Fi dropped
  once, for 38 seconds, 17 seconds before the phone's first network card appeared. Later
  restarts didn't repeat it.
- The finished image is on the phone.
- After the review:
  - Put an image on the phone whose `init` acts as if USB refused the network card. The
    serial shell came up alone, as intended.
  - `scripts/push_to_phone.py` could check a file before all of it had arrived, and a
    listener left by an interrupted run took the next file. Its serial way still got stuck
    on large files. All fixed: 100 MB over the network three times, 7 MB over serial.
  - Emulator tests repeated with the final RAM disk; both pass.
  - The laptop's Wi-Fi was moving between two access points around the time it dropped, so
    that may have nothing to do with the phone.

### Accelerometer, light and proximity on Linux 7.4
- Found the sensors in the device tree overlay in `odmdtbo`, which nobody had looked at
  yet. Read the addresses it lists: a QMA6981 and an STK3311-X answer.
- Linux has no driver for the QMA6981 or its relatives, so wrote a small one from the
  datasheet and the stock kernel. The stock kernel also writes `0x6d` to register `0x71`,
  which the datasheet doesn't mention. It made no difference to the readings, so left it out.
- The phone stands on its right long edge in front of the webcam, top to the viewer's right.
  Measured, in 100 readings over 10 seconds: x -9.98, y 0.22, z 1.16, total 10.05 m/s²
  (9.95 to 10.11). So X and Z point the right way. Y was close to 0 and is only known from
  Android's setting. The total is 2.5% high; the datasheet allows 5% in the gain alone.
- With the vibrator on, Z varied ten times as much as at rest (0.25 against 0.02 m/s²).
- Light: 16.5 lux. Setting the external monitor to 0 and 100% gave 5 and 15 to 23 lux, three
  times in a row. The phone's own screen and the laptop's built-in one made no difference.
- `stk3310` now corrects for the glass. It also takes the interrupt's trigger from the device
  tree: it waited for an edge, which can't come if the chip raised its interrupt before the
  driver started.
- Proximity interrupt, by moving the thresholds around the resting value: one interrupt per
  crossing, none in between. An interrupt raised while no driver was there is handled when
  the driver starts.
- 4000 readings in 3 seconds: no bus errors, no odd values. Both emulator tests pass.
- The kernel grew by 4 KB to 1682 KB.
- The finished image is on the phone.
- After the review: if the bus fails while the proximity interrupt is being handled, the
  driver now waits a second before it tries again. Otherwise a level interrupt would bring it
  back at once, for ever. Not provoked on the phone. `sensors`, four cores, and the touch,
  button and charging drivers work with the finished image.

### All 2 GB of memory on Linux 7.4
- Read the device tree that `lk` hands over, its own memory and the memory controller's
  protection registers on the running phone, with a test image that has `/dev/mem`. They
  agree with the disassembly of the preloader and `lk`. The map is in
  [device.md](device.md#memory).
- First try died before it could log. The new split alone, with 512 MB, worked. QEMU's
  `vexpress-a15` has its memory at the same address and crashed the same way with 2 GB:
  Linux can't handle memory that ends at exactly 4 GB. Leaving out the last 4 KB fixed it,
  there and on the phone.
- Started with 11 MB for the screen reserved (2008 MB in `free`), then 3 MB (2016 MB).
- Wrote `src/memtest.c`. Zeros, ones, two mixed patterns, each place's own number, its
  inverse, random and one moving bit: 1936 MB on four cores, no errors, 53 seconds, at
  most 50 °C.
- The same with 1792 MB, while the network moved 1.9 GB, storage 1.9 GB and the touch
  controller was polled: no errors, no wrong checksums, no restart. The screen's memory had
  the same checksum before and after.
- The webcam shows the picture unchanged while memory is full.
- Let the watchdog restart the phone with memory full, twice. The crash log was readable, up
  to the last line. The second time nobody caught it, and our system was back after 15
  seconds. An ordinary restart also took 15 seconds.
- A checksum of `system` differed from the backup. It is one file, and the 512 MB kernel
  reads the same, so memory isn't the cause. Noted under the known fault in `device.md`.
- Both emulator tests pass. The kernel grew by less than 1 KB, to 1683 KB.
- The finished image is on the phone.

### Touch through its interrupt on Linux 7.4
- Read the stock driver and the controller's firmware to see how a lift is reported. The facts
  are in [device.md](device.md#touch-controller).
- Before: 33 interrupts per second on the I2C bus with nobody touching. Now: none, and no touch
  interrupts either, in 44 seconds with the finished image and `tap` running.
- The driver polls until the first interrupt, so a wrong interrupt can't lose touch: with the
  interrupt masked from the start it went on polling and followed a finger, and stopped
  polling at the first interrupt. Without the line in the device tree it polls for ever.
- With a finger down and 100 ms without a new report it asks the controller. With the
  interrupt masked just before the lift, the finger was released after about 95 ms.
- No hand was there. A test image with `/dev/mem` and `/dev/i2c-0` changed the controller's
  own picture of the untouched panel, which makes its firmware report a real finger. One
  and two fingers, a drag, one off the bottom edge, one along the left edge, and lifts at
  all corners and edges: every finger came up again.
- A finger held for 4 seconds was lost for 0.2 seconds after 2 seconds, the same with polling.
  Probably an effect of the simulation.
- Broke the controller with a finger down: stopped it, put an endless loop into its
  firmware, made it crash. Each time the finger was released within about 0.15 seconds, and
  touch worked again when tried 2 seconds later. The same after a reset and a crash with
  no finger down. Two mistakes found that way: a
  reset alone didn't end the loop, and the pulses after a crash kept putting off the check.
  While a restart can't work it tries again every 2 seconds.
- Not noticed: a controller that stops while nobody touches, without a pulse. Seeing that
  would need regular reading, as in the stock driver. Polling didn't recover from it either.
- Suspend and resume were changed to match but can't be tried yet.
- Both emulator tests pass. The kernel grew by 1 KB to 1683 KB.
- The finished image is on the phone.
- After the review: one failed read no longer restarts the controller, only two in a row.
  A restart that fails no longer upsets the supply's on and off count or repeats its message.
  Not provoked on the phone; the finished image starts, polls and goes quiet as before.

### Torch on Linux 7.4
- Found the pins in the stock overlay and the order of the pulses in the stock driver's
  machine code, and compared both with the chip's data sheet. The facts are in
  [device.md](device.md#torch).
- `leds-pwm` can't give the 5 ms pulse the chip needs first, and `leds-sgm3140` has no PWM, so
  there is a small new driver, `leds-sgm3785`. Mainline's PWM driver works unchanged.
- Measured on the pin: 10, 20 and 30 % high, 18.3 kHz. The first try gave 9 kHz, below what
  the chip allows, because the PWMs count at half the bus clock. Fixed in the clock driver.
- Webcam in a dark room, fixed exposure, screen off. 12 flashes of 1.5 seconds: the first
  three chose the part of the picture to look at, the other nine gave +4.2 to +4.7, +9.0 to
  +9.3 and +12.3 to +12.5 for the three levels. With the torch off: between -0.2 and +0.6.
- The charger gives on average 18, 38 and 53 mA more at the three levels, 3 or 4 readings
  each. Single readings of neighbouring levels come close to each other, and one where the
  charger was pausing is left out. This is only the charger's share, not the LED's current.
- The light sensor, on the front, shows no change: 15 steps with and without the torch.
- Battery and processor stayed at 30 and 38 degrees. No flash was longer than 1.5 seconds, so
  longer use is not tried.
- Filmed with the torch on: an ordinary restart, a panic, and a restart by the hardware
  watchdog, as after a hang. Each ended the light, and it stayed off until our system was
  back. For the test the panic's 5 seconds were cut to 1 and the watchdog's 31 to 2.
- Writing 10 to the LED gives 3. `torch` leaves the LED off after its time is up, Ctrl+C, a
  closed connection and `kill -9`.
- Both emulator tests pass. Four cores, sensors, charging, network and backlight work, and the
  touch and button drivers load. No new errors in `dmesg`. The kernel grew by 2 KB to 1685 KB.
- The finished image is on the phone.

### SD card slot on Linux 7.4
- **No card was in the slot.** With the supplies on and the pins driving, nothing answered
  the start commands of SD, MMC or SDIO cards, and no line was held up by a card. So reading,
  writing and speed are untested.
- Found by moving the clock at 1.6 kHz and watching the pins: nothing came out until the bits
  that cut the pins off were cleared. The facts are in [device.md](device.md#sd-card-slot).
- `vmch` and `vmc` were at 3.3 V, so they are only switched. From reading the code, not
  tried: if `vmch` is ever left at another voltage, the kernel refuses to switch the card on.
  `vmc` would also be accepted at 1.8 V, which is too low for a card's start.
- The same command took 7.25 times as long at 26 MHz as with the new clock source; 188 MHz
  should give 7.22.
- **The eMMC is still read only.** The driver used to protect everything; now each controller
  decides, and only the slot may write. Tried on the phone, as root:

  | | |
  |---|---|
  | Open `mmcblk0`, `mmcblk0p12` (`expdb`) and `mmcblk0boot0` for writing | "Read-only file system" |
  | The same after `BLKROSET`, which is what `blockdev --setrw` does | The same. The call reports success, but the devices stay read only |
  | Write command sent past the block device, to `expdb`, carrying the block's own content | "refused CMD24", block unchanged |

  All of it again with a device tree that calls the eMMC a removable slot: the same. With every
  property of the slot, `no-mmc` too, the controller still said "read only", by its address.
  That one finds no eMMC at all, so there was nothing to write to.
- Card detect interrupt: switching the pull resistor of GPIO 3 to down and up, as a card would.
  One interrupt each, one search for a card after the first, nothing in between.
- Asking for a card every second filled the log with warnings. Timeouts in an empty slot are
  now silent. In 15 idle seconds the processor spent one hundredth of a second on everything,
  by the kernel's own rough count.
- FAT32 and exFAT: a partition with a 40 MB file and a name with Latvian and Japanese letters,
  written, mounted again and read back, on images in the phone's memory. The laptop's `fsck`
  found no fault.
- `/dev` now keeps itself up to date, so a card's device files appear and go with it.
- `vendor` read completely, same checksum as the backup. Four cores, sensors, torch, charging,
  network and backlight work, and the touch and button drivers load. No new errors in `dmesg`.
  Both emulator tests pass.
- The kernel grew by 70 KB to 1755 KB: exFAT 33, FAT32 with its name tables 35, the slot 2.
- The finished image is on the phone.
- After the review: the filter refuses data that is marked as both read and write, timeouts
  are only silenced for the slot, and `init` finds the eMMC by its controller, not its name.
  On the finished image, `mmcblk0`, `expdb`, `nvram` and `boot0` still can't be opened for
  writing after `blockdev --setrw`.
- `scripts/build_kernel.sh` warns when `build/linux` has changes that aren't in
  `kernel/patches`.

### Processor speed and idle on Linux 7.4
- New: a clock for the processor in our clock driver, and `kernel/parts/cpufreq.dtsi`. The rest
  is Linux's own (`cpufreq-dt`, `schedutil`, thermal). Facts and registers are in
  [device.md](device.md#processor-speed-and-idle).
- **No voltage was changed.** `vproc` was read: 1.15 V. At that the stock kernel's table allows
  1001 MHz at most, so the three higher speeds are left out.
- **Speed**, measured with `src/cpuspeed.c` on each of the four cores: 333.2, 499.8, 666.4, 833.0
  and 999.7 MHz. The program itself shows 0.13% too little. All twelve settings of the divider
  were tried by hand first.
- **By load:** in 30 idle seconds 92% of the time at 334 MHz, 7% at 1001, with 40 changes. With
  all four cores busy it stays at 1001.
- **When hot**, with made-up temperatures and four busy cores: 1001 MHz at 61 °C, 834 at 62.5,
  667 at 63.5, 501 at 64.5 (499.8 measured), 667 again at 61, and 1001 at 59.5.
- **Power:** about 15 mA less when idle, because the clock now stops while all cores wait. No
  saving with four busy cores. The table and the method are in device.md.
- **30 minutes of changing load**, all at the same time: 1.5 million speed changes, partly at
  random and partly by `schedutil`; the memory test 18 times; `vendor` read 41 times, always
  with the backup's checksum; 302 rounds of 40 MB over the network and back, all identical,
  15.0 MB/s to the phone and 13.6 from it. No errors, no stalls, no restart. Hottest 58.4 °C. The
  phone's clock stayed within 0.02 seconds of the laptop's.
- For these tests only: a switch to stop charging, direct access to registers, made-up
  temperatures and choosing speeds by hand. None of it is in the finished image.
- Deeper idle states are not added. What they would take is in device.md.
- Four cores, sensors, charging, network, eMMC and backlight work, and the touch and button
  drivers load. No new errors in `dmesg`. Both emulator tests pass. The kernel grew by 23 KB to
  1778 KB.

### Screen driver on Linux 7.4
- New: `kernel/parts/display.dtsi`, and eleven patches: display clocks, MT6580 in
  `mediatek-drm`, mmsys and mutex, the panel in `panel-sitronix-st7703.c`. Facts are in
  [device.md](device.md#display). Chosen over a small driver of our own because the graphics
  chip (`lima`) needs DRM anyway, and little had to be added: most of this hardware is in Linux.
- **No regulator was touched.** The panel's two supplies are plain switches that the
  bootloader leaves on and we leave on. Panel commands, their order and the waiting times are
  the stock kernel's; `lk` has the same table.
- Two faults in Linux's DSI driver came up, both fixed: it registered its host, which can start
  the whole display, before it had asked for its interrupt; and its interrupt handler waited
  without a limit, which stopped the core and with it USB.
- At first the brightness didn't change any more. The measured currents gave it away: the same
  saving at every brightness. The PWM was missing in the mutex.
- **Off and on** 120 times in a row, twice, on two builds. A camera filmed it, and every frame was
  compared with the picture before. With the screen on, the average difference was at most 4.7
  of 255; a dark screen gives 39, red and blue swapped 13, the picture moved by 4% of the
  camera's width 11, by 1% 6. Smaller shifts than that would go unnoticed.
- Colours by camera: red, green, blue, white, black, gradients and edges are right.
- Four cores testing memory don't starve the display: still 60 pictures a second, no underflow.
- Came back after 16 restarts of the finished image, half of them with the screen off. Six of
  those were checked by camera: three by comparison, three by eye, as it had lost its focus. Also after a panic, a watchdog restart and a hang, all with
  the screen off.
- One stuck core still doesn't restart the phone, because another core feeds the watchdog.
- A driver that can't find its panel, and a build without `display`: the bootloader's picture
  stays, and USB comes up.
- `tap`, the text console and brightness work, also when drawing while the screen is off.
- Power button: BusyBox's `acpid` runs the new `screen` command. Tried with made-up key
  presses, not with a finger.
- For these tests only: a switch to stop charging, one to crash, direct access to registers.
- Four cores, sensors, charging, network, eMMC (`boot` matches the backup), memory size, and the
  drivers for touch and buttons work. No new errors in `dmesg`. Both emulator tests pass.
  The kernel grew by 150 KB to 1928 KB.
- The review compared all 23 panel commands with the stock kernel: the same, byte for byte. It
  feared that keys wake the screen and that it goes dark after 10 minutes. Neither applies:
  `tap` puts the console in graphics mode, and `consoleblank` is 0.
- Known, and only a matter for other MediaTek chips: patch 48 touches the display before
  switching on its power domain. Fix that before offering it to Linux.

### Graphics chip on Linux 7.4
- New: `kernel/parts/gpu.dtsi`, and five patches: the chip's clocks, its power domain in
  `mtk-pm-domains`, and the names for the device tree. `lima` itself is unchanged. Facts and
  measurements are in [device.md](device.md#graphics-chip), how to try it in [gpu.md](gpu.md).
- **No voltage was changed, and no regulator is in the device tree for it.** The five speeds are
  the ones in the stock kernel's own table, all at 1.15 V.
- **Real drawing:** Mesa 25.2.7 from Alpine, in the phone's memory only, reports "Mali400".
  `src/gputest.c` draws three pictures and compares 262144 pixels each with what the processor
  works out. Hidden surfaces and textures are exact, blending is at most 1 of 255 off. The same
  test on Mesa's software renderer gives the same pictures, so what we compare with is right.
- At first some pixels were 1 or 2 off. That was OpenGL's dithering, which is on by default; the
  test now switches it off.
- **All memory:** 1548 MB filled with pictures by the chip and read back through it, all exact. The
  memory controller's protection registers were the same before and after.
- A turning cube on the screen, seen by webcam, at 60 pictures a second.
- **15 minutes of everything at once:** 5988 checked pictures, all right; the cube for about
  half of the time; the memory test 13 times without an error; `boot` read 409 times, always with
  the backup's checksum; 30 MB over the network 167 times from the phone and 166 times to it, all
  identical; the screen off and on 20 times, and the light alone 5 times. Nothing new in `dmesg`.
  Hottest 60.5 °C. The chip was mostly at 107 MHz, because checking keeps the processor busier.
- **3 minutes more with the chip at full speed too:** no errors. It reached 62 °C, and both
  the processor and the graphics chip slowed down by a step, to 834 and 416 MHz, and came back.
- **Screen off while a program draws on it:** the `screen` command did nothing then, because
  Linux ignores the framebuffer while a program has the screen. Now it switches the light at
  least. The Power button, `tap` and `screen` were tried with made-up presses and touches, before,
  during and after the cube.
- `CONFIG_PM` is new for the whole kernel. It lets the eMMC's controller sleep, too.
- For these tests only: a switch to stop charging and direct access to registers.
- Four cores, sensors, torch, charging, network, eMMC, backlight and memory size work, and the
  drivers for touch and buttons load. In `dmesg` only the harmless regulator message is new. Both
  emulator tests pass. The kernel grew by 48 KB to 1976 KB.
- After the review: `CONFIG_PM` would let the USB controller sleep while the cable is out.
  Waking up was never tried and needs a hand, so `init` keeps the controller awake, as it was
  before.

### Sound on Linux 7.4
- New: `kernel/parts/sound.dtsi` and eight patches. Three are new drivers: the audio front end and
  a sound card in `sound/soc/mediatek/mt6580`, both after Linux's MT6797, and the power chip's
  converters in `codecs/mt6350.c`. Linux's driver for the amplifier, `aw8738`, now sends its pulses
  without being interrupted, as a pause could select a louder mode, and switches the amplifier
  off at a panic or restart. `src/sound.c` plays, records and sets volumes. Facts and measurements are in
  [device.md](device.md#sound), how to use it in [sound.md](sound.md).
- **No voltage was changed and no supply switched.** The volume can't go above the stock system's.
- **Each path was checked with tones** of at most a second, 26 dB or more below the most: with
  the phone's own microphone, and the webcam's for loudspeaker and earpiece. While one path plays,
  the registers show the others off. The headset socket carries what the loudspeaker plays, as
  they share an output.
- Both built-in speakers get only the left channel. The front end now mixes both into it.
- **Found on the way: the first version froze the battery's ADC.** It switched the 26 MHz for
  the power chip off while silent, as the stock kernel does. Voltage, current and temperature
  then stayed at their last values without an error, also for the charger. Now that clock is left
  alone. Test images with that fault ran for up to 50 minutes in all while charging, at about
  4.15 V. The charger's own limit of 4.2 V works without the ADC.
- **Amplifier off:** heard by webcam for a panic and a restart in the middle of a tone, seen on
  its GPIO for a killed program.
- **Headset, without one:** a plug, a microphone and three buttons were pretended with registers.
  Plugging, unplugging, and every press and release arrived, and the sound moved there and back.
- **10 minutes of everything at once**, on the finished code: an inaudible tone played and recorded
  at the same time through the chip's digital loopback, without a gap in either direction, and
  the recording clean to 98 dB below full scale. Meanwhile 136 times 64 MB over the network, 24
  times 400 MB from eMMC, the turning cube for half of the time, then 23 rounds of checked pictures
  and of the screen off and on. Nothing new in `dmesg`. 44 °C at the end.
- Earlier runs of this kind had gaps in the recording. That was our own test program: it took sines of
  ever larger numbers, which gets five times slower after some minutes.
- Four cores, sensors, charging, network, eMMC, screen and graphics work, and the drivers for touch
  and buttons load. Nothing new in `dmesg`. The emulator tests pass, and `W=1` shows no warnings.
  The kernel grew by 71 KB to 2047 KB.
- All recordings stayed in memory, were only searched for the tone, and are gone.
- For these tests only: a switch to stop charging, one to crash, direct access to registers.
- Not tried: a real headset, music, anything louder than 26 dB below the most, other
  programs than ours.

### Charging stops when the readings stand still
- The frozen ADC showed that the charger couldn't notice such a fault. Now it compares the
  battery's voltage with charging paused and with charging on. They are never exactly equal
  on a working ADC, so three equal rounds in a row stop the charging.
- Tried with a test image that switched the ADC's clock off for 70 seconds while charging:
  stopped after 22 seconds, with the status "Unknown", and went on charging within 1 second
  after the clock came back. No false alarm in the rounds before and after.

### The radio block starts, Wi-Fi waits for a decision
- New: a driver for the block that Wi-Fi, Bluetooth, GPS and FM share, in six patches with its clock,
  power domain and reset, `kernel/parts/radio.dtsi`, and `scripts/extract_wifi.py`. How it works
  and what is left is in [radio.md](radio.md). It is not in the normal image.
- **On the phone:** the chip's ID is `0x6580`, its processor answers, takes both patches from the backup
  and restarts. Each answer was the one that the stock driver expects.
- **Stopped at the transmitters' supply.** A fuse asks for 3.5 V, and the stock driver sets that. Ours is
  at 3.6 V, and we don't change voltages. So the radio was never calibrated or used, nothing was
  sent or received, and there is no Wi-Fi driver yet.
- The supply was on at 3.6 V for about 0.6 seconds at a time, in its low power mode, as stock has it
  until it reads the fuse. In the first, slower try it was 8 seconds. **No voltage was changed.**
- 50 times on and off: 0.64 to 0.68 seconds each, then all of it off again by its registers.
- **Found on the way:** the first version kept the graphics chip's power domain on. Linux waited for
  a driver for a device that never gets one. Seen in the registers, and fixed.
- This phone's calibration passes the vendor's checksum. It was read from the backup and never
  printed. The test images with it were only on this phone and in `build/`.
- Four cores, screen, graphics, sound, sensors, charging, network and eMMC came up, and the drivers for
  touch and buttons load. Nothing new in `dmesg`. The emulator test passes, no warnings with `W=1`.
- For these tests only: a switch to start the block, and one to show registers.
- Not done: measuring the current, and anything that needs Wi-Fi.

### Restart by hardware when too hot, and when one core is stuck
- New: two patches, for the watchdog and the temperature driver, a "hot" trip point at 117 °C in
  `kernel/parts/thermal.dtsi`, and the kernel's own checks for stuck cores in
  `kernel/phone.config`. Registers are in [device.md](device.md#restart-by-hardware).
- **Found out first, by changing registers:** it fires when a reading falls below the limit, and "the
  hottest of three" really is that. Each sensor in turn got an input that reads low: each time
  the phone restarted. With none it didn't.
- **The limit:** the register holds 2771. The vendor's formula gives 2771 for 117 °C, and turns 2771
  back into 117.0 °C for the middle sensor and 116.8 for the other two. Ours: 117.05 and 116.8.
- **Limit at 49 °C in a test build**, then load: restarted after 11 seconds, at the limit, with the
  kernel's own temperature control switched off.
- **All four cores hung, interrupts off**, limit 4 to 5 °C above idle: restarted after 0.4 and 1.2
  seconds. With the limit at 117 °C the watchdog did it after about 30. The preloader's note
  tells the two apart. Our system came back by itself each time, in about 15 seconds.
- **One core stuck**, seconds until the restart:

  | Core | Interrupts on | Interrupts off |
  |---|---|---|
  | 0 | 33 | 21 |
  | 1 | 29 | 28 |
  | 2 | 32 | |
  | 3 | | 28 |

- Tried first: a panic when RCU, a part of the kernel that waits for all cores, sees a stall. That
  needs no new code. It took 26 seconds with interrupts on, but an idle phone didn't notice a core with
  interrupts off for minutes. Its warning also made the check we use now start over, 54 seconds
  instead of 29, so it comes after 60 seconds now.
- Feeding the watchdog only after each core has run something was not tried: the kernel's checks
  also leave a message in the log about what was stuck.
- **No false alarm in 64 minutes** with the limit at 117 °C, 30 of them under the same changing load as in
  "Processor speed and idle": 1.9 million speed changes, the memory test 18 times, `vendor` read 41
  times and 310 rounds of 40 MB over the network, all correct, hottest 58.1 °C. Then idle with
  five minutes of full load in between. A program looked at the readings every 5 ms: the lowest
  was 3244, and the limit is 2771. No core was reported as stuck.
- **Blank fuses**, made up in a test build: the phone starts, and the limit is 2822 from the vendor's
  standard values. On this phone that would really be 111 °C.
- **A sensor that reads nonsense from the start**, in a test build without the shutdown at 100 °C:
  the restart by hardware stays off, and the phone stays up. With that shutdown the kernel would switch
  the phone off, as before.
- **Idle current:** less than 1 mA difference with either part switched off, the same as between
  two equal states. Eight rounds, charging stopped.
- **Size:** the compressed kernel grew by 4 KB to 2051 KB.
- The finished image started four times in a row and set the limit after 0.7 seconds each time. Four
  cores, screen, graphics, sound, sensors, charging, network and eMMC came up, and the drivers for touch and
  buttons load. The emulator test passes, no warnings with `W=1`.
- For these tests only: a switch to hang cores, direct access to registers, one to stop charging and
  choosing speeds by hand. None of it is in the finished image.
- Not tried: really reaching 117 °C, and a stuck core while the phone is under load.
- After the review: the driver says so if the hardware restart is still off after 30 readings.
  Not provoked. The charger's check for a frozen ADC, added earlier, was reviewed too. Known
  gap: it only looks while charging. If the ADC freezes with a full battery, the phone may
  not start charging again. It can't overcharge that way.

### Sleep on Linux 7.4
- New: 16 patches (0074 to 0089), the commands `suspend` and `autosleep`, and the setting
  `/etc/autosleep`, which is off. How to use it: [device.md](device.md#sleep).
- All tests ran with the cable in. What needs a finger or no cable is in
  [drivers.md](drivers.md#waiting-for-the-user).
- **Found and fixed on the way,** each seen on the phone:
  - the read-only eMMC refused to sleep, and with it the whole phone,
  - the watchdog stopped first and started last, so a driver that hung would have left a dead phone,
  - the network over USB went on sending into a switched off controller,
  - waking lit a screen that had been off,
  - a short press of Power was lost, as the button is released before the driver looks,
  - volume buttons and headphones would have woken it too.
- **200 sleeps in a row, no failure**, up to 4 seconds each, half of them through `suspend` with the screen
  off. The alarm woke it every time. After each one: USB back within 2 seconds, clock right,
  8 MB from the eMMC right, temperature read and charging. After every tenth, pictures from the
  graphics chip right to the pixel. Then the picture on the screen, sensors, sound, torch, four
  cores and 400 MB from the eMMC were right, and 50 seconds of load on everything. Touch and buttons
  only as far as their drivers go: nobody touched the phone.
- Falling asleep takes 0.12 seconds and waking 0.34, until programs run.
- **60 minutes asleep**, before the review: clock 0.05 seconds off before and after, everything worked.
  After it 30 minutes, woken on time: clock 0.02 seconds off, everything worked.
- **While something runs**: music goes on with 0 gaps, pictures from the graphics chip are right to the
  pixel, and the network goes on after USB is back. With the screen off before, it stays off.
- **Made-up signals:** plugging the cable in or out wakes it. Power switches the screen on, 3 of 3
  times, and after an alarm it stays off, 3 of 3. The made-up press doesn't wake by itself, as it
  begins behind the power chip's interrupt. The alarm comes through the same interrupt and does wake it.
- **Broken on purpose.** A driver that refuses: everything wakes and works. Seconds until the watchdog's restart:

  | Hang | Seconds |
  |---|---|
  | While falling asleep | 31 |
  | Just before the cores stop | 33 |
  | A core while asleep | 29 to 35 |
  | While waking, with 5 to 8 seconds asleep | 38 to 41 |

  Our system was back 12 to 13 seconds later each time.
- **Current:** the table is in [device.md](device.md#current-while-asleep). Each change was measured
  by sleeping with and without it in turns.
- **With the slower idle clocks**, awake: 170 seconds of eMMC, graphics, memory, network and sound at once, no
  errors, 48.6 °C.
- **After the review:** the bus to the power chip no longer depends on UNIVPLL, which now stops in the vendor's
  order. It was on 26 MHz before too, so nothing was wrong. `suspend` doesn't try again after a button or the
  cable. The charger shows only complete measurements. Not provoked: a temperature clock or a
  USB PHY that fails to start after waking.
- For these tests only: a driver that makes up signals and hangs and changes registers during a sleep, and a
  switch to stop charging.
- The 200 sleeps ran on the final code plus that test driver. The 30 minutes, and music across a sleep,
  ran on an image of exactly the committed code. The finished image slept once and woke, and `autosleep` left it
  awake with the cable in. The emulator test passes, no warnings with `W=1`.

### Internet through the laptop
- With the user's sudo password, tried the commands in [device.md](device.md#network-over-usb) on the
  image with suspend. Ping, DNS and a download of 10 MB in 1.5 seconds worked. Afterwards the
  laptop's forwarding and firewall were as before.

### Tests by hand
With the user, on the images with suspend:
- **Sleep without the cable:** a short press, a long press and plugging in the cable each woke the phone at
  once, with the screen on after the presses. Volume buttons and touching did not. Sleeping by itself
  is now on.
- **Touch:** taps, lines and two fingers. A finger at rest for 14 seconds gave 60 reports a second without a gap, and
  none after it was lifted.
- **Sensors:** all five positions were named rightly, with 8.9 to 10.4 m/s2. A lamp gave 10,000 lux instead of 2. A
  finger next to the earpiece gave 470, against 5 before.
- **Power off** without the cable works, and so does starting without it. But then USB never came up when
  the cable was plugged in. Cause: nothing told the USB controller that there is power on the cable, see
  [device.md](device.md#network-over-usb). Reproduced with `COLD_USB=1`: nothing in 90 seconds without
  the fix, up after 10 seconds with it. Then tried again by hand: USB came up as soon as the cable was in.
- **Holding Power** with the screen on restarts the phone after several seconds, back to our system.

### A plan for maphOS
- New: `roadmap/`, with a master plan and a file for each task. Only documents, no code, and nothing
  on the phone.
- New rule for all code but the kernel, in `CLAUDE.md`: modules with a README, a pure core and fuzzing.
- Tried on the laptop for it: Alpine in a container, and the small model Needle with Latvian commands. Results are in
  [the master plan](../roadmap/masterplan.md#what-we-measured).
- Licence changed by the user's decision: GPL-3.0-only for our own code. `kernel/` stays GPL-2.0-only.

### Writing to `userdata` on Linux 7.4, on the laptop
**Nothing of this part ran on the phone.** What came after is in the next section.

- New: four patches (0091 to 0094), `kernel/parts/userdata.dtsi` and two test variants of it,
  `storage` and a `reboot` that stops it first, and ext4 in the kernel. What is refused and why is in
  [device.md](device.md#what-keeps-the-rest-of-the-chip-safe).
- **Found while preparing:** our backup of the second partition table is a copy of the first one.
  The real second copy, in the chip's last sectors, was only saved on 2027-01-02.
  It and today's state of five partitions are now also outside the laptop, see
  [backup.md](backup.md#two-states-of-five-partitions).
- **The rules by themselves** (`scripts/test_guard.sh`): every limit, then 197 million random checks
  against a second set of rules written in another way, and against a made-up card that obeys
  whatever gets through. No difference. Then the rules were broken on purpose in 55 ways, one at a
  time, and the test noticed every one. At first it missed four, so it got direct tests for those.
- **The real driver in an emulator:** QEMU got a model of this storage controller, in
  `emulator/`. It was written after what the driver expects, so it shows what the
  driver sends, not how the real chip behaves. After each test, everything outside
  `userdata` was unchanged, and the emulator's own list had no forbidden command:

  | Test | Result |
  |---|---|
  | Writing off, or only logged | Nothing written |
  | 57 raw commands as root, past the block layer | 9 passed, 48 refused, as intended |
  | Writing to other partitions as root, and with moved or resized ones | Refused |
  | 5 wrong partition tables and a card of another size | Stays read only |
  | Formatting, then five ways of restarting | Files there, check clean |
  | Resets and power cuts in mid-write | Comes back, what was synced is there |
  | System suspend, three times during writes, and crashes after a suspend | Goes on afterwards |
  | Restarts, resets and power cuts with a card without reliable write, and one without cache | The same |
  | Commands that get lost at random, 700 to 900 writes | Errors are reported, no wrong data without an error |
  | Damaged file system, or a check that hangs | Phone starts, shell works, `storage` says what to do |

- **The second look by itself:** with a first look that lets everything through, in a throwaway kernel,
  the one at the registers still stopped 42 of what were 46 commands then. The other four had a wrong block count, but
  stayed inside `userdata`.
- Two faults found this way and fixed: `reboot` killed itself when the shell had a file open, and
  `storage stop` said it was done while a shell was still in `/root`.
- ext4 with its journal, not btrfs or f2fs: it is the best tested, has a repair program, and comes back
  after a power cut. It doesn't notice damaged file contents, which btrfs would. That matters on this
  flash, so look at it again if reading everything back on the phone shows errors.
- **Size:** the image grew from 3.2 to 3.9 MB, by ext4 and its check and format programs.
- **After the review**, which found no way around the rules: the chip's write cache stays off. Before, the
  kernel could only turn it on after a suspend or a reset of the chip, when the block layer already
  believed there was none, and then wouldn't flush it. Every longer write now tells the chip its length
  first. When writes are only logged, a refused one isn't tried again. `storage` commands wait for each
  other, and `reboot` also writes out an SD card.

### Writing to `userdata`, on the phone
2027-01-02. The user approved wiping `userdata`; nothing else on the chip was written but `recovery`, by fastboot.

- **Nothing outside `userdata` changed.** All other partitions, the first 34 and the last 1024 sectors were read
  twice before the first write and twice after the last test. Only `recovery` differs, where our images go. Not even
  `expdb` changed. The preloaders can't be read through our kernel: they were as in the backup before the
  first write, and **still have to be read again with mtkclient**, with the user there.
- **First only logged:** the image with `userdata-log` showed the writes it would let through and sent none.
- **Refused, as intended:** eight raw writes to `cache`, `expdb`, the sectors right before and after `userdata`,
  across both of its edges, and one without its length. Tried on the logging image and on the one that writes.
- **First writes:** one sector each in the middle, at the start and at the end. Only that sector changed.
- **The whole partition** written with a pattern and read back: no error and no wrong byte. 6.6 MB/s to write, 11.9 MB/s to
  read, each with the time for making or checking the pattern. The processor stayed near 40 °C.
- **Restarts while four programs wrote:** 20 clean ones and 10 by the watchdog, then 4 and 3 more after 15 seconds of
  sleep in mid-write. What was synced was there every time. After each watchdog restart the journal
  was recovered by itself.
- **Everything at once:** four busy cores, six files of 150 MB and 156 MB over USB in 4 minutes, all correct. 57 °C at most.
- The wear values were the same after writing everything once.
- The phone now runs the finished image, with `userdata` formatted and empty. Formatting took 23 seconds
  and is needed only once.
- Mistake: a hash run was started at 3.72 V, and the battery fell to 3.68 V, below our limit of 3.7 V. `hash_storage.py`
  now looks at the battery first.
- Not tried: sleep by itself without a cable, `poweroff`, a real power cut, and `reboot` with an SD card in.


### Wi-Fi: voltage, and the vibrator's
Work on the laptop only. The phone was in use for the suspend measurements.

- The user approved 3.5 V for the radio and Android's voltage for the vibrator.
- The regulator driver for the power chip can now set a voltage, on these two supplies only and to one
  value each. Everything else is refused.
- The radio driver sets what the fuse asks for, reads it back and stops if anything differs.
- Found the vibrator's voltage in Android: 3.0 V. Evidence in [device.md](device.md#vibrator).
- Compiled without warnings. Nothing tried on the phone.

### Wi-Fi: driver and login, on the laptop only
The phone was still in use for other measurements.

- **Driver** on `mac80211`, about 1,900 lines, from the vendor's source and checked against the sizes in the
  phone's own module. Compiles without warnings with `W=1`. Nothing of it has run.
- **Login:** `wpa_supplicant` 2.11 with wolfSSL 5.9.6, cut down to WPA2 and WPA3: 864 KB, and 90 KB for
  `wpa_cli`. The library passes its own tests, built with our settings.
- **In the emulator** with two simulated cards, 42 checks pass: scan, wrong password, WPA2, WPA3, download,
  names, connecting again after the access point was gone, after sleep, and after the supplicant died, nothing left after
  `wifi off`, and the password in no command line, environment or kernel log.
- **Found by the test:** an ordinary server on the cable's address answers on Wi-Fi as well. That is how
  `push_to_phone.py` receives files. `/init` has a rule against it now.
- Also found: our first settings left the library without random numbers. WPA3 refused to work, nothing worse.
- Sizes: kernel 2351 KB instead of 2047, image 4.0 MB without the firmware and 4.7 with it. The two login
  programs make the RAM disk larger.
- The ordinary emulator test passes too. What happens on the phone without firmware was not tried.

### Wi-Fi: after the review, on the laptop only
Another look at the code before it runs for the first time. Nothing was tried on the phone.

- **Voltage:** a fuse that asks for 3.6 V would have passed without a change, as the supply starts there. Now
  only 3.5 V is accepted.
- **Keys:** the driver waits until the firmware has carried out the command, so the first packets can't overtake it.
  What should be encrypted and has no key is dropped.
- **Crash fixed:** switching Wi-Fi off under traffic could have used memory that was already freed.
- **Limits per country:** compared with the phone's own module, field by field. Our country `EU` isn't in its table, so
  the firmware would have got no limits with it. Our own cap of 20 dBm was there. Now it gets what
  stock sends in Europe.
- **Refused:** calibrations with two features that this phone's doesn't have and nobody has understood.
- Protected management frames: no longer trusted unseen. To be tested on the phone.
- Without firmware in the image there is one plain line in `dmesg` instead of an error.
- New: `scripts/check_wifi_closed.py`, for the test from the laptop that nothing on the phone can be reached.
- Where each layout comes from is in [radio.md](radio.md#the-wi-fi-interface).

### Wi-Fi and sleeping by itself, on the laptop only
- On top of `main` with sleep now. Our five kernel patches are 0091 to 0095.
- **Wi-Fi goes off before the phone sleeps and comes back after it**, in the background. The driver could also sleep with the
  radio on, but then the whole phone would wait for its firmware when it wakes.
- **Traffic keeps the phone awake:** `autosleep` waits while the phone sends one packet or more per second.
- **In the emulator:** connected again 6 seconds after a pause. 4.2 of them went into the scan, as the simulated card
  has many channels. The phone has 13, so it should be faster there. Not measured.
- With a made-up screen and battery: sleeps when idle, not during 25 seconds of ping, and again after it.
- `autosleep` and `wifi` are split as `CLAUDE.md` asks now: a pure core in `rootfs/lib`, and a README for each. 820,000
  random inputs found no difference to a second version of the rules, written in Python.
- New: a password with a tab or another control character is refused. The supplicant wouldn't take it.
- Both emulator tests pass, and the phone's image builds. Nothing tried on the phone.

### Wi-Fi: after the second review, on the laptop only
- **The check from the laptop** expected an answer to a packet that the phone drops, so it would have failed on a phone
  that is closed. It was tried without the phone's `rp_filter` setting. Now tried with it between two pretend machines:
  passes, and fails without the rule of `/init` or without `rp_filter`.
- **Others in the Wi-Fi can't keep the phone awake** with pings or attempts to connect: only packets on TCP connections and
  UDP packets that the phone sends count. In the emulator it sleeps under ten such attempts a second, and stays
  awake with a download of five small packets a second.
- **The network's name** is no longer called out on every scan. For hidden networks there is `wifi join hidden`.
- `suspend` switches Wi-Fi off before it sets the alarm, so a short alarm can't ring meanwhile. The supplicant isn't
  started again while the phone is about to sleep.
- **Driver:** the timer of a scan is gone for certain when Wi-Fi stops, and sent data is no longer reported as dropped.
- Found by the emulator test: `wifi off` could leave an empty folder in `/tmp`, as it cleaned up before its programs had
  ended. The login was gone. It waits for them now.
- Still a guess: that the chip refuses old data frames sent again. It is in the list for the phone.

### Wi-Fi and the vibrator on the phone
First time on the phone, in the user's network with the user's permission. The cable was in all the time.

- **Vibrator:** at 3.0 V, read back, and the accelerometer notices it. Nobody has felt it yet.
- **3.5 V for the transmitters:** the fuse says 3.5, one field of the register changed, read back right.
- **Calibration:** the radio's answer was 630 bytes and not the 6 we expected, so the driver stopped as it should. The phone's own
  stock driver ignores exactly this answer. Ours accepts it now if type, length and status are right.
- **It works:** firmware, scan, joining on the first try, downloads with 31 to 39 Mbit/s. Table in
  [radio.md](radio.md#what-was-measured).
- **50 times off and on, 5 sleeps, 6 crashes of the firmware** during downloads: always connected again by itself. All of it on a
  kernel that checks locks (`DEBUG=1`, new), without a warning.
- **Fixed on the way:** two reasons why Linux refused the driver, and a crash of the kernel when the driver was bound a
  second time. After that crash even `reboot -f` hung, as the crash held a lock. A full memory with
  `panic_on_oom` restarted the phone, from the login over the cable.
- **The login stays in memory:** name and password were searched for in all files of `/root`, `/data`, `/etc` and `/tmp`, in
  the kernel's log and in the command lines of all programs. They are only in `/tmp/wifi/config`.
- `wifi off` no longer leaves small files of `wpa_cli` in `/tmp`.
- For these tests only: a switch to crash the firmware, one to stop charging, and a line for each beacon. None of it is in the finished image.
- **After a crash of the kernel the phone restarts by itself** (`PANIC_ON_OOPS`, new). Provoked with a lock held: back in our
  system after 22 seconds, and files written and synced before it were intact.
- **The refusals of the eMMC's write guard after waking** are the same twelve as at the start, see
  [device.md](device.md#what-keeps-the-rest-of-the-chip-safe).
- **The check from the laptop passed:** of 65535 ports on the Wi-Fi only the test's own server answers, and the login doesn't.
- **Found by random input:** `autosleep` would have stopped at a count like `08`, as the shell takes it for octal. Our count never
  looks like that. Fixed, and a normal test now.
- The RAM disk isn't made by `build_kernel.sh`. The first images of the day had an old one, so the measurements ran
  with the `wifi` command from before the last point about `/tmp`. The finished image was built and checked again after it.
- **An hour of scans** while connected: 861, none of them empty, no ping lost, 43 downloads worked.
- **Found in that hour:** `wpa_supplicant` grew by 8 KB with every scan, to 7.6 MB, though it always used the same 44 KB itself. The
  C library of Zig 0.17 leaves freed memory behind on a phone with four cores. Fixed with `src/one_heap.c`: 1.1 MB after
  32 scans, as at the start. The hour itself wasn't repeated with it.
- **After the final review:** two locks of the Wi-Fi driver were touched after their memory was freed, only in `DEBUG=1`
  kernels. Found by reading. Unbinding and binding worked four times before and after the fix, and the kernel's check
  for freed memory said nothing either time, so that test doesn't prove the fix.
- The check from the laptop asks UDP 67 too now. That part was tried by itself: refused over Wi-Fi.

### Alpine, and no restarting for ever
Items 22 and 26. Alpine 3.25.1 in a folder on `userdata`, beside our system in RAM. How to use it: [device.md](device.md#alpine).

- **Decided: beside, not in place of ours.** Nothing that happens to Alpine can take away the shell over USB. Entered with `chroot`, all
  its processes in one control group, so stopping it is sure.
- **Decided: the restart's history is in memory, not on the flash**, as using the flash may be what crashes. 4 KB next to the
  kernel's crash log, and the preloader's reason for the restart, which the launcher passes on. Seen on the phone: 2 after `reboot`, 1
  after the watchdog.
- **Where Alpine comes from:** signature checked with the release key, hash in the repository, checked again on the laptop and the phone.
- **Found by random input:** a damaged letter at the end of a line, or inside the restart's reason, counted as a good one. The shell
  compares in UTF-8 unless told otherwise. Both are normal tests now.
- **Found in the emulator:** the way into Alpine moved its caller into Alpine's control group too. A stop script that ignores the
  signal to end could have held up a shutdown. `startup start` by hand, soon after the start, did everything a second time.
- **Found in the emulator, on a busy laptop:** a crash that comes a second after mounting was blamed on Alpine, as that was starting by
  then. The next start left out Alpine and crashed again, the one after was a normal one: for ever. Now a crash without Alpine
  leaves out the storage too, and a check of all orders of crashes says four in a row at most.
- **The worst cases, on the phone, each from a normal state, and nobody touched anything:**

  | What | What happened |
  |---|---|
  | Crash at each mount | 1 crash, then a shell without storage, 37 s after the restart. Twice |
  | Crash 4 s after each mount | 2 crashes, then a shell without storage, 66 s after the restart |
  | Crash at each start of Alpine | 1 crash, then storage and shell without Alpine |
  | A hang while Alpine starts, made by stopping what feeds the watchdog | The watchdog ended it after 36 s, then the same |
  | Alpine's libraries gone; Alpine gone | Storage and our shell, also for the login over the cable |

- **The watchdog during `apk add`**, 5 times in a loop of installing and removing four packages: files all right each time, nothing for
  `apk fix` to repair, packages install afterwards.
- **Sleep:** 12 s, with a program in Alpine that counts the seconds. It went on afterwards.
- **Wi-Fi in Alpine:** `apk` straight over Wi-Fi, 3.5 s for `htop`. `wifi` works inside too.
- **The login stays in memory:** name and password are in no file under `/data` and `/etc`, not in the kernel's log and in no command
  line. The same for a made-up login given to `wifi join` inside Alpine. The search found a marker that was put there for it.
- **Still only the cable's login listens**, seen with `netstat` on the phone and from the Wi-Fi side in the emulator.
- **A crash in Linux itself, found on the phone:** the first limit on a group's writing (`io.max`) ended the kernel, if set within 5 minutes
  of a start. Linux counts time from 5 minutes below zero, and on 32 bit a group that was never used looks as if it began in
  the future. Fixed in `block/blk-throttle.c`, with a test in the emulator. On the phone 1 MB/s holds now, 20 seconds after a start. Worth
  reporting to Linux; that hasn't been done.
- **`test_storage_emulator.py hash` was broken** since it asks for the battery first, which the emulator lacks. Mended.
- **Emulator tests need a free laptop:** six of them ran out of time or lost track while kernels were built beside them. All passed
  when repeated without that.
- **Not tried:** the button that leaves out Alpine, a real power cut, and what a long press on Power gives as the restart's reason.
  They need hands, see [drivers.md](drivers.md#waiting-for-the-user).

### Alpine and crashes: after the review, on the laptop only
The phone hasn't seen these changes yet.

- **The restart's reason is a set of flags.** Read from the preloader's code, table in [device.md](device.md#restart-by-hardware). We only knew 1 and 2
  as crashes; any other value would have made the phone restart for ever. Now each flag that means a crash counts, and after
  five starts in a row that end early for any reason, storage and Alpine are left out.
- **A start that hangs** was never learned from: restarting the phone marked it as fine. Now it is tried once more, then left out.
- **The test of Alpine's shell** relied on Alpine's own `timeout`. Our side counts the 10 seconds now.
- **`alpine install` could have deleted `/root`**, if somebody had renamed Alpine while it ran. It refuses now, as `alpine remove` did.
- **The serial shell read `/root/.profile`**, so a bad file there could lock it up. Found while checking the review. It doesn't any more.
- **A missing record is told**, and nothing is written into it after a restart has begun.
- **`share_internet.py`** let the phone reach the laptop's own services and network. Now only ports 80 and 443 on the public internet,
  and it connects to the very address that it checked.
- The check of the rules walks every order in which starts can end, as the reviewer's model did, and agrees with that.

### Alpine and crashes: the changes after the review, on the phone
- **Reasons for a restart, read on the phone:** 2 after `reboot`, 2 after a panic, 1 after the watchdog. As in the table.
- **Crash at each mount, crash at each start of Alpine, a hang ended by the watchdog:** one crash each, then a shell, with nobody
  touching anything.
- **Alpine's shell hangs, and the phone is restarted each time:** tried twice, left out the third time, and normal again once mended.
- **Quick restarts:** as soon as Alpine runs, 3 of 3 count as clean. Twice in a row within 5 seconds of a start, Alpine is left out once.
- **A `/root/.profile` that never ends:** the serial shell doesn't notice. The login over the cable hangs until Ctrl+C.
- **The web proxy:** `apk` works through it. The laptop itself (`localhost` and its address on the cable) and the router are refused.
- **Wi-Fi:** joined, slept 12 s, connected again, and the login is in no file, log or command line.
