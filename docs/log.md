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

### maphOS: the container, building and checking
- Steps 1 and 2 of [task 00](../roadmap/00-dev-environment.md): `maphos/sim`, `maphos/check`, and the modules `fuzz` and
  `container-test`. How to use them is in [maphos/README.md](../maphos/README.md#building-and-checking).
- libFuzzer works on Alpine with ordinary Rust 1.91.1, and sees which code runs. It found a planted bug behind six
  certain bytes in about a second, twice with the same input.
- Landlock works inside the container, tested with each check.
- A window can be shown from inside without any network: Wayland and X11 both answered. No window of ours exists yet.
- After a review: the source can only be read from inside, except with `maphos/check cargo`. The laptop's `/etc/hosts` is no longer
  copied in. Ending `maphos/check` ends its container. A core with the feature `fuzz` that isn't listed fails a test.
  Fuzzing now finds 16-bit numbers, measured in [its README](../maphos/modules/fuzz/README.md#how-it-works).

### maphOS: the device layer and the made-up world
- New in `maphos/modules/`: `device-api`, `phone-api`, `sim-api`, `wire` and `world`. Only on the laptop, nothing on the phone.
- Checked `device-api` against the documentation of ModemManager and oFono, not against a modem. It fits, except mainly that
  they often can't say why a call ended. The list is in [its README](../maphos/modules/device-api/README.md#checked-against-real-modems).
- Fuzzed each core for 40 seconds: `wire` 560,000 runs, `device-api` 1.4 million, `world` 46,000. Nothing found in these. Before that,
  a shorter run found that the world's time could reach the last number there is, where nothing can come after it.
  Time now ends after 3000 years.
- Eight faults put into `world` on purpose, such as not holding the first call, were each found by its fuzz target.
- Then a review of these five, and its findings fixed:
  - `sim` alone knows which programs should run, so it can be quiet while the world is stopped on purpose. The fuzz target for
    that rule asks three programs while they work, and finds it when the rule asks only once.
  - Holding or resuming a call is refused while another one rings here, as a real modem would answer that one.
  - The alarm and the time since the start can't be missing any more, only the time of day.
  - `watch` tells of each command that was carried out, for `sim record`. For a screen there are only the messages so far.
  - Texts from one person keep their order.
  - Each fix was taken out again once, and a test failed each time.

### maphOS: what a screen is made of
- New in `maphos/modules/`: `ui`, with the tree, layout, themes, taps and keys, rules and drawing. Only on the laptop, nothing on the phone.
- Then a review of it, and its findings fixed. The main ones:
  - Keys and typing went to a field or button with a dialog on top of it. Now they stop there, and the focus is back when the dialog is gone.
  - Very large text made the program end. It is at most 2000 pixels high now.
  - A tap by label scrolls until nothing floats over the button. If that can't be, nothing moves.
  - `sim_api::Tree` has the scale of the screen, so `height >= 48` means the same on each.
- The fuzz target of `ui` is part of `maphos/check` now, and works out from the described tree alone what a tap or a key may reach.
- Each fix was taken out again once, and a test failed each time.

### maphOS: scenarios, and a faster check
- New in `maphos/modules/`: `scenario`. The language of `sim` and of scenario files, `expect`, playing and recording. The scenario with
  mum, dad and the battery from the task runs in a test, on the real `world` with a tiny phone made for the tests. The program
  `sim` doesn't exist yet. The language is in [its README](../maphos/modules/scenario/README.md#the-language).
- `sim-api` has a new question, `rules`: a screen tells which rules for every screen it breaks.
- Fuzzed `scenario` for a minute, 190,000 runs. Nothing found.
- `maphos/check` runs test programs at the same time, and the short round of fuzzing too. Warm it took 73 seconds, and now
  19 to 27, with other builds going on. Most of it was the test of the fuzzer itself, which looked for six certain bytes, twice.
  Now it looks for four.
- Then a review of `scenario`, and its findings fixed:
  - `expect` and `wait` don't find what nobody can see: scrolled away, with opacity 0, or covered as a whole.
  - `tap` with a role fails if something else was tapped, and a reply of the wrong kind ends the run.
  - `wait` and `time +` work with the real clock too, by sleeping. Tests go on with the clock that is moved by hand.
  - `!=` fails if there is nothing to compare. Errors no longer suggest what can't be meant.
  - A tap on something without a label gives a comment in the recording, as the screen didn't say where it was.
  - A test program that ends with 255 no longer stops the tests after it.
  - Each fix was taken out again once, and a test failed each time. Fuzzed for 45 seconds, 188,000 runs. Nothing found.


### maphOS: the phone service
- New in `maphos/modules/`: `phone`, and `phone-world` with everything that needs the phone and the made-up world together. Calls, texts,
  missing devices, faults, restarts, and turning off at 0 % work by command. No screen yet. Only on the laptop.
- What the phone does when something fails is in [its README](../maphos/modules/phone/README.md#when-something-goes-wrong).
- 17 tests start the real programs and take about a second together. They never sleep, and each has its own folder.
- Fuzzed for a minute or less each: both cores together 63,000 runs, and the phone with a device layer that talks nonsense 135,000. Nothing
  found in these. Before that, it found that `Order` of `device-api` didn't allow an alarm that was on its way while another one rang.
- 25 faults put into `phone` on purpose. 23 were caught by the two together and one by the nonsense alone. The last, keeping a call that isn't in
  the whole state any more, can't happen with this world, and has a test of its own. At first one more was missed, that the phone
  tries only once to hang up: the fuzz target now checks that, and makes what the user wants next go wrong more often.

### maphOS: faults found by reviewing the phone service
- **The fuzz target did not check that a call the user hung up has ended,** although the lines above said so. It does now.
- **Texts:** one that can't be stored is refused (`NotStored`, new in `phone-api`) and not shown as `failed`. None is sent while the phone is off. An
  answer after the 30 seconds still counts, so a later "delivered" finds its text.
- **Strange files in `data/texts`** stop nothing any more and stay where they are. One text that was too long had left every screen without a
  picture, and a file with the highest number had made new texts replace each other.
- **Devices:** one that never answers is `missing` after the second time and no longer `asking` for ever. Alarms without an answer don't pile up.
- **The repeated alarm** is now set again after a second even if something is asked all the time. What `quiet` can't know about it is in
  [the README](../maphos/modules/phone/README.md#when-something-goes-wrong).
- **The fuzz rules got stricter:** a text may be sent only in the step in which the user is told `Ok`, and every text is a different one.
- **Why the engine missed what the seeded test found:** its inputs had at most 14 bytes, even after 20,000 of them. Now they are long from the start,
  for all modules. The short round reaches about twice as much of both, see [fuzz](../maphos/modules/fuzz/README.md).
- Each fix was taken out again once, and a test failed each time.

### maphOS: the test screen
- New in `maphos/modules/`: `test-screen`, `screen-program` with what every program with a screen shares, and `screen-world`, which tests
  the real world, phone and test screen together. No window yet, only commands and pictures. Only on the laptop.
- New in `sim-api` and `ui`: pressing keys and the power button, a tap by role and label, the theme's colours by name, and
  asking a screen which rules it breaks.
- Each page keeps all rules of `ui` at the A30's size and at 1080x2400, light and dark. Looked at the pictures too, and corrected a few pages.
- 10 tests with the real programs take about a second together. They never sleep, and each has its own folder.
- Fuzzed for 45 seconds each: `screen-program` 3,350 runs, `test-screen` 5,791. Nothing found in these. Before that, it found that a finger
  lifted outside the screen was reported as a tap that can't be repeated.
- 12 faults put in on purpose, one at a time. A test or the fuzz target caught each. Three were caught by the fuzz target alone.

### maphOS: the command `sim`, and scenarios as tests
- New in `maphos/modules/`: `sim`. `maphos/sim start --headless` starts the world, the phone and its screen, and everything in the language of
  scenarios can be said to them. `play` plays files, `record` writes one. No windows yet. Only on the laptop.
- `maphos/scenarios/` has 9 scenarios, and `maphos/check` plays them. The one from the roadmap with mum, dad and the battery works exactly as it is
  written there.
- New in `scenario`: `press`, a tap by role as one message, `kill` and `restart`. A colour that the theme doesn't have is an error. `ui` had
  a comparison of its own, which is gone.
- **Different from the design:** `sim record` counts for quiet, or a tap and a call could be written down in the wrong order.
- The 11 tests with the real programs take 1 to 2 seconds together, all scenarios included. They ran 24 times with others going on, and never failed.
- Tried from the laptop: two phones at once, mum calls, tree, tap, picture, and recording. A command takes about a quarter of a second.

### maphOS: a window
- New in `maphos/modules/`: `window`, a thin shell around winit and softbuffer for `test-screen` and `controls`. Only on the laptop.
- Its example ran from inside the container on niri, with Wayland and through Xwayland: it opened, was woken by another thread once a
  second, drew only then, and closed itself. A picture of the X11 window, with a 1080x2400 phone shrunk, looked right.
- Not tried: a real mouse and keyboard, as that needs a person, and a display with more than 100 %.
- niri saved no picture of the window when asked to, for an unknown reason. So the Wayland one wasn't looked at.

### maphOS: two windows, and the controls
- New in `maphos/modules/`: `controls`. `maphos/sim start` opens the phone and its controls, and every command works on them. Only on the laptop.
- Closing the phone ends everything, closing the controls only them. F12 is the power button. The clock is the laptop's, in its time zone.
- New in `sim-api` and `world`: `time_skip`. The controls can't know when all is quiet, so they skip time in one go.
- `sim record` writes clicks in the controls as the commands they cause. Recorded with real windows and played without them.
- Four new scenarios with taps in the controls, among them both stories of "Done when".
- Opened three times on niri, the clicks by command. **Idle:** 50 ms of processor time in 30 seconds for all four programs, and none in another 20.
  **A change** takes about 8 ms at 540x1132, and 30 to 50 at 1080x2400, where shrinking was made twice as fast.
- The laptop was locked then, and niri closes no windows while it is. So a small relay between the window and niri sent the "close", and ended
  to see what happens when the desktop goes away: the programs say so.
- Not tried: a real mouse and keyboard, F12 among them, what it looks like on the desktop, a display with more than 100 %, and X11 with both windows.

### maphOS: findings of a review of the test screen and `ui`
- **Calls keep their order.** A second call that came in used to put its `Refuse` and `Answer` where `Hold` and `Keys` of the first one were. Now it comes
  below. What ends a call is always on the left and `Answer`, `Hold` and `Resume` on the right, so a call that moves up can't turn a tap into the opposite.
- **Checking the rules** of a screen with 500 contacts took 20 seconds in the build of `sim`, and now 43 ms. `ui` looks only at what lies at a place.
- A list with more than can be seen has a bar.
- A tap on a screen that is off or has no connection says so, and so does the power button without a connection. A tree that is too long for a line says what to ask for
  instead. What the phone can't read is shown, and can be asked again.
- Each fix was taken out again once, and a test failed each time.

### maphOS: findings of a review of `sim` and the recorder
- **Two commands at once** no longer lose a program from the list. They lock `run/lock` and read the list again under it.
- **The recorder's states** moved from the shell of `sim` into `scenario`, and are fuzzed. That found one more fault while it was written: a screen that went
  before the world had answered was written down as restarted. While the world is gone no time is recorded any more, as nobody could play it.
- A recording is replaced as a whole, and one that can't start leaves no file. A broken or older list doesn't stop `start`.
- `maphos/sim` names a wrong word also when no phone runs, `reset` works on a stopped one, and `stop now` stops nothing. It has tests of its own, with a
  script in place of Podman.
- Four new scenarios: calls in both directions at the same moment, one of them lost by the modem, hold on a call you started, and why a call fails
  without a network.
- Ten fixes and waits were taken out once each, and `maphos/sim` was put back to the old one. A test failed each time.

### maphOS: findings of a review of the controls and windows, and how to use it all
- **Nothing in the controls moves by itself any more.** A double click on "Anna calls" rang and hung up at once, as the call pushed its buttons under the mouse.
  Calls, what went wrong and the faults have places that are always there, and the buttons of a call stay where they are.
- **Skipped time** is recorded as `time skip 1m`, a new command. As `time +1m` a replay could end differently.
- **The laptop's sleep** counts for the phone's clock. Rust's clock stands still then, so the world asks Linux for one that doesn't. The
  controls hear of each new minute, also while the phone's screen is off.
- **When the desktop ends**, everything ends, as if the phone's window was closed. Tried with Weston in a container, which was killed. On X11
  the library ends the programs itself, so world, phone and container stay.
- Two quick clicks on `Clock +1 hour` are two hours. `tap "calls"` no longer takes the modem away. `4G` and `call-start` are called that everywhere.
- The fuzz target of the controls checks all rules, and that nothing moves, after each step. Before, one of its assertions couldn't fail.
- Each fix was taken out again once, and a test failed each time. Fuzzed for 60 to 75 seconds each: `controls`, `world`, `scenario`. Nothing found.
- New: [maphos.md](maphos.md), for people and agents. Each command in it was run, but for deleting the data folder by hand.
- **Task 00 is done.** Warm, all tests take 20 seconds and the whole `maphos/check` 30, with the laptop's load at about 5 of 8 processors.
- Not tried: a real mouse and keyboard, and a laptop that really sleeps.

### maphOS: texts from the phone are seen in the controls
- **First try by hand, with a real mouse and keyboard:** it works. One thing was missing: what the phone sent was nowhere in the controls.
- The world now keeps to whom a text went and what it says. The controls show the latest 20 under "Texts from the phone", with "on its way", "delivered"
  or "failed", and `maphos/sim situation` prints them. New scenario: `controls-texts-sent`.
