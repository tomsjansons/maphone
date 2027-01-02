# Linux 7.4 on the A30

Runs on the phone since 2026-12-31. The kernel is 2.0 MB, against 6 MB for the stock
one. It starts by itself at power on and runs `src/tap.c`.

| Part | State |
|---|---|
| Four cores, timer, watchdog, restart | Works |
| USB serial shell | Works, after fixing a lost packet in the USB driver |
| Network over USB | Works: 22 MB/s to the phone, 15 MB/s from it, no lost packets, serial shell usable meanwhile. IPv4 only. See [device.md](device.md#network-over-usb) |
| Internet through the laptop | Commands written down, not tried |
| Screen | Works, with off and on: `screen off`, `screen on`, or the Power button while `tap` runs. 240 times in a row, each checked by camera. Off saves 170 mA at normal brightness. `mediatek-drm` with our additions; `/dev/fb0` and the text console sit on top of it. See [device.md](device.md#display) |
| Screen without that driver | Works through `simple-framebuffer`: until the driver takes over, when it fails to start, and when `display` is left out of the build. No off and on then |
| Backlight | Works, 20 to 1023 and off confirmed by camera |
| Torch | Works, three levels, confirmed by camera. Run `torch 2`, Ctrl+C stops it. Off at start, and after a restart or a crash. At most 1.5 seconds at a time tried. The brighter camera flash is left out. See [device.md](device.md#torch) |
| Storage | Works, read only but for `userdata`. `boot` and `vendor` match the backup |
| Writing to `userdata`, files that stay | Works: the whole partition written and read back without a fault, 20 clean restarts, 10 watchdog restarts in mid-write, and sleep during writes. About 7 MB/s to write and 12 MB/s to read, with the test's own work included. ext4, home folder and settings are kept. Writes anywhere else on the chip are refused. See [device.md](device.md#files-that-stay) |
| SD card slot | Ready, but no card was in it: nothing has been read or written yet. Empty slot, clock, pins, supplies and the card detect interrupt tested. Writing is allowed here and nowhere else. Up to 47 MHz at 3.3 V; the faster 1.8 V modes are left out. See [device.md](device.md#sd-card-slot) |
| FAT32 and exFAT | Work, tried on images in memory. 68 KB of the kernel |
| Battery measuring and charging | Works, about 470 mA, up to 4.20 V. Stops if the readings stand still |
| Touch | Works: ten taps, ten circles, up to the left edge. Uses its interrupt, so nothing runs while nobody touches, and restarts the controller when it stops during a touch or crashes. Tried with one and two fingers: 60 reports a second while a finger rests, none afterwards. See [device.md](device.md#touch-controller) |
| Volume and Power buttons | Work: 13 of 13 presses counted, codes 115, 114 and 116 |
| Vibrator | Works at 3.0 V, as in Android: the accelerometer notices it clearly. Nobody has felt it yet. See [device.md](device.md#vibrator) |
| Memory | All of it: `free` shows 2016 MB, against 1969 under Android. Tested with eight patterns on four cores. One program can use about 1 GB. See [device.md](device.md#memory) |
| Processor temperature | Works, calibrated: 37 °C idle, 50 °C after 90 seconds of full load. `/sys/class/thermal/thermal_zone0/temp`, in thousandths |
| Accelerometer | Works: 10.0 m/s² at rest, notices the vibrator. Gravity points the right way for the one position tried |
| Light | Works: 5 to 23 lux, following the brightness of a monitor in front of it |
| Proximity | Steady 5 to 6 with nothing near, interrupt works. Covering it not tried |
| Clock | Works: sets the system's time at start, keeps time through restarts, no measurable drift in 4 minutes. UTC, same year numbering as Android |
| Alarm | Works while running. Switching the phone on with it not tried |
| Coming back after a crash | Works: a watchdog restart returns to our system instead of Android, see [device.md](device.md#getting-into-each-mode) |
| After a crash of the kernel | Restarts by itself into our system, 22 seconds. Synced files stay. If the storage or Alpine is the cause, it is left out after a crash or a few, so it doesn't restart for ever. With any other cause, or a crash before `/init` runs, it still does; then only the laptop gets in, with `scripts/try_kernel.py`. See [device.md](device.md#after-a-crash) |
| Alpine Linux beside our system | Works: version 3.25.1 on `userdata`, with `apk`. Installed from the laptop in 6.4 s. Our own system stays in charge, and its shell comes up when Alpine is missing, broken or crashes. Runs 5.5 s after the kernel starts; our shell after 2.0 s, before all this 1.6 s. See [device.md](device.md#alpine) |
| Sandboxes and limits, for maphOS | Work: Landlock, seccomp filters, control groups for processor, memory, processes and storage, namespaces. Shown on the phone with `src/sandbox_test.c`. Costs: [below](#what-the-options-for-alpine-and-maphos-cost) |
| Stopping when too hot | Works: powers off at 100 °C, like Android. With USB plugged in it restarts instead. Real power off without USB not tried |
| Restart by hardware when too hot | Works: at 117 °C, like Android, also while all four cores hang. On from 0.7 seconds after the kernel starts. Doesn't help if the sensors stand still at a low value. See [device.md](device.md#restart-by-hardware) |
| Restart when a core is stuck | Works: one core that hangs, with or without interrupts, restarts the phone after 21 to 33 seconds. All four: after 30 |
| Processor speed | Works: 334 to 1001 MHz by load, all four cores together. More needs a higher voltage, which we don't touch. See [device.md](device.md#processor-speed-and-idle) |
| Idle | The processor's clock stops while all cores wait, which saves about 15 mA. The vendor's deeper states are left out |
| Sleep | Works: `suspend`, or by itself a minute after the screen went off, if no cable is in. About 43 mA asleep, an estimate: roughly two days from full, against 30 hours with only the screen off. Woken by the Power button, the cable and the alarm, all tried by hand without the cable. See [device.md](device.md#sleep) |
| Slowing down when hot | Works: processor and graphics chip get slower in steps from 62 °C |
| Graphics chip | Works: `lima` with both pixel processors, 107 to 501 MHz by load, off while unused. A turning cube at 60 pictures a second. Programs need Mesa, which isn't in the image: see [gpu.md](gpu.md) to try it and [device.md](device.md#graphics-chip) |
| Sound | Works: loudspeaker, earpiece and microphone, each checked by measuring tones. Headset: plug, microphone and button only tested with made-up signals. Volume can't go above Android's. 10 minutes under load without a gap. Run `sound`, see [sound.md](sound.md) and [device.md](device.md#sound) |
| Wi-Fi | Works: 2.4 GHz with WPA2, 31 to 39 Mbit/s, by the command `wifi`. WPA3 only tried in the emulator. Connects again by itself, also after sleep (5 s) and after a crash of its firmware (7 s). Connected and idle it takes 5.5 mA. Off until used. Needs the firmware from the backup, see [radio.md](radio.md) |
| Bluetooth, GPS, FM | Not yet. They share Wi-Fi's radio block, which starts and takes its patches |
| Modem, cameras | Not planned so far |

To build and start it, see [build.md](build.md).

**The phone no longer starts Android by itself.** `para` holds a note that makes the
bootloader start `recovery`. To get Android back, from fastboot:
`fastboot flash para backup/a30/full/para.bin`. Android then restores its own
`recovery`.

## What the options for Alpine and maphOS cost
All in `kernel/alpine.config`. Each group added by itself to the kernel from before, which was 2,558,952 bytes:

| Group | Added to the image |
|---|---|
| Landlock | 17.7 KB |
| seccomp with filters | 2.1 KB |
| Control groups: processor, memory, processes, storage | 68.8 KB |
| Namespaces, with System V IPC | 28.3 KB |
| What ordinary programs expect, file rights, the record of the last start | 18.7 KB |
| All together, measured in the finished kernel | 140.4 KB, now 2,699,352 bytes |

Memory was only measured for all together, see below.

- **The image:** 5.59 MB of the 16 MB in `recovery`, against 5.44 MB before.
- **Memory on the phone:** the kernel keeps 2.1 MB more for itself (`MemTotal`). With Alpine running and nothing in it, 24.5 MB are in
  use 2 minutes after the start, against 22.9 MB before. So 3.7 MB of 2 GB altogether.
- **They work, shown on the phone** with `src/sandbox_test.c`: Landlock (version 12) and a seccomp filter refuse what they should, a
  program over its limit of 32 MB ends and nothing else does, a fifth of a core stays a fifth, the eleventh process is refused, and
  a program in namespaces of its own sees only itself. Writing held to 1 MB/s takes 4.0 s for 4 MB, against
  0.3 s without. That one needed a fix in Linux, see the patch "blk-throttle".

# The plan it came from

Researched before anything was built. Kept for the parts still to do.

## Starting point
Linux 7.4 (released 2026-12-20) has very little for this chip. "Similar" means the
driver exists for related MediaTek chips and needs MT6580 details added.

| Part | In Linux 7.4 | Work |
|---|---|---|
| CPU, timer, interrupts, UART | Yes, in `mt6580.dtsi` | Phone's own device tree. One CPU core until we add start-up code for the others |
| Watchdog (`mtk_wdt`) | Similar | Small |
| Pins and clocks | Similar (`mt6735`, `mt2701`); no `mt6580` file | Medium: tables of registers |
| Power chip MT6350 | Not found; MT6323 is there | Medium |
| USB (`musb/mediatek`) | Similar | Medium: needs clocks, power and USB PHY |
| Storage (`mtk-sd`) | Similar | Medium. Keep it read-only |
| Volume Up (`mt6779-keypad`), I2C (`i2c-mt65xx`) | Similar | Small, after pins and clocks |
| Touch, GSL968 at I2C bus 1, address `0x40` | `silead` handles sister chips | Small to medium; needs the chip's firmware table |
| Screen | `mediatek-drm` and an ST7703 panel driver, neither for our parts | Large |
| Wi-Fi, Bluetooth, modem, GPU | Wi-Fi/modem no; GPU has `lima` | Not planned |

## Where to get the missing details
- [obraxys/kernel_3.18.79](https://github.com/obraxys/kernel_3.18.79): working code
  for this chip. Its drivers won't compile on 7.4, because the kernel's internal
  interfaces changed. We read the register details there and write new, smaller code.
- Our `boot` dump: device tree (`build/stock/a30.dts`) and the panel's exact start-up
  commands, somewhere inside `build/stock/vmlinux.raw`.
- Our running system: a working reference to compare registers and pins against.

## Steps
Each step ends with something we can see. Stop and rethink if one fails.

1. **Tiny kernel in the emulator.** Start from `tinyconfig`, add only what our
   `init` needs, boot it with `scripts/test_emulator.sh`. Record the size.
   *Done when:* the shell works in the emulator.
2. **First sign of life on the phone.** Phone device tree, 2 GB RAM at `0x80000000`,
   one core. Show text with `simple-framebuffer`: the bootloader leaves the panel
   running from memory at `0xbf500000` (11 MB, 540x1132, 2176 bytes per line).
   *Done when:* kernel messages appear on the phone's screen.
3. **Stay alive.** Watchdog, pins, clocks, power chip.
   *Done when:* it runs for 10 minutes.
4. **USB serial**, through the current `configfs` interface.
   *Done when:* the shell from `rootfs/init` answers on the laptop.
5. **Touch and buttons.** *Done when:* `src/tap.c` works again.
6. **The rest, as wanted:** all four cores, battery, read-only storage.
7. **Real screen driver**, see below.
8. **Shrink.** Drop what we don't use, optimise for size, try XZ compression, and
   record the size after each change.

## Screen
**Step A, no driver.** `simple-framebuffer` only needs an address and a size. The
picture works as long as nothing turns off the display's clocks or power. We can't
switch the panel off and on, or change anything about it. This may be enough.

**Step B, a real driver.** Done on 2027-01-01, see [device.md](device.md#display). The plan was:
1. *Panel:* find the table of start-up commands and timings for
   `hct_st7703_dsi_vdo_qhd_ivo_55_dzx` in the stock kernel or `lk`, and add it to
   `panel-sitronix-st7703.c`. Commands from other ST7703 panels are a guide to what
   the table looks like, not a substitute.
2. *Display hardware:* teach `mediatek-drm` the MT6580 blocks that fetch the picture
   and send it (`OVL`, `RDMA`, `DSI`), plus their clocks.
3. *Backlight:* the `DISP_PWM` block or the power chip. Not known yet.

*Done when:* the screen turns off and back on, and `src/tap.c` still draws.

## Risks
- **No text output before the screen or USB works.** Step 2 may just be black. After
  a crash we can boot the stock kernel and look for messages saved in RAM at
  `0x83f10000` (`pstore`). Whether they survive the restart is untested.
- **The bootloader edits the device tree** and applies an overlay from `odmdtbo`
  before starting the kernel. It may refuse a tree that lacks what it expects.
  Check this in the `lk` dump before step 2.
- **Wrong voltages could damage hardware.** Don't change regulator voltages. Read
  what the bootloader set and leave it.
- Test in `recovery` only. To go back, flash `build/maphone-recovery.img`.

## Fallback
If steps 2-4 get stuck, build the 3.18.79 source instead, add the touch and screen
drivers, and shrink that. It is older, but the chip support is complete.
