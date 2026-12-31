# Linux 7.4 on the A30

Runs on the phone since 2026-12-31. The kernel is 1.3 MB, against 6 MB for the stock
one. It starts by itself at power on and runs `src/tap.c`.

| Part | State |
|---|---|
| Four cores, timer, watchdog, restart | Works |
| USB serial shell | Works, after fixing a lost packet in the USB driver |
| Screen, through `simple-framebuffer` | Works, confirmed by eye. Colours were swapped; the fix is not yet confirmed |
| Backlight | Accepts values; not yet confirmed by eye |
| Storage | Works, read only. `boot` and `vendor` match the backup |
| Battery measuring and charging | Works, about 470 mA, up to 4.20 V |
| Touch | Works: one tap gave one circle. Corners not yet tried |
| Volume and Power buttons | Devices are there; need a finger to confirm |
| Vibrator | Accepts commands; the supply is set to 1.2 V, so it may be weak |
| Memory | 512 of 2048 MB used, on purpose |
| Processor temperature | No sensor driver. One minute of full load was fine |
| Wi-Fi, Bluetooth, modem, GPU, sound, cameras | Not planned so far |
| Real screen driver (off and on, sleep) | Not started |

Build and start it:

```sh
python3 -I scripts/extract_touch.py build/stock/vmlinux.raw build/touch-firmware
python3 scripts/build_image.py
NAME=final SMP=1 FINAL=1 scripts/build_kernel.sh phone clocks pinctrl pmic emmc backlight touch smp
tools/venv/bin/python scripts/try_kernel.py build/k/final.img
```

The source is `build/k/linux-7.4` with `kernel/patches` applied, in a git worktree at
`build/k/wt/all`. Leave out `FINAL=1` for a test build, which restarts by itself after
a minute unless the laptop reaches it.

**The phone no longer starts Android by itself.** `para` holds a note that makes the
bootloader start `recovery`. To get Android back, from fastboot:
`fastboot flash para backup/a30/full/para.bin`. Android then restores its own
`recovery`.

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

**Step B, a real driver.** Three parts:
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
