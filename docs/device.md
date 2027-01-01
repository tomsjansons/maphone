# Device: Blackview A30

Read over adb on 2026-12-31 unless marked otherwise.

## Identity
- Fingerprint: `Blackview/A30/A30:8.1.0/O11019/1543486136:user/release-keys`
- Security patch 2018-11-05, kernel built 2019-03-26
- Announced July 2018 (web listing)
- USB in Android with adb: `0e8d:201c`

## Boot state
- Bootloader **unlocked** on 2026-12-31 with `fastboot flashing unlock`. It was
  locked before, with verified boot `green`.
- Fastboot shows up as `0bb4:0c01`, product `K80_BSP`, largest download 128 MB
- Userdata is not encrypted

## Kernel
`Linux 3.18.79+ #2 SMP PREEMPT armv7l`, built with Linaro GCC 6.3.1.
Full config: [kernel-3.18.79.config](../device-info/kernel-3.18.79.config).

| Feature | State | What it means for us |
|---|---|---|
| initramfs, gzip | yes | We can boot from a RAM disk |
| `DEVTMPFS` | **no** | Create `/dev` nodes ourselves (mdev or mknod) |
| `VT`, framebuffer console | **no** | No text console on screen; draw to `fb0` |
| `USB_G_ANDROID`, `USB_F_ACM` | yes | USB serial shell should be possible, see below |
| `USB_CONFIGFS` | **no** | Use the older `android_usb` sysfs interface |
| RNDIS function | not seen as its own option | USB networking is unconfirmed |
| `UNIX98_PTYS`, `INPUT_EVDEV` | yes | Terminals and touch/buttons work normally |
| `NAMESPACES`, `SYSVIPC`, `FHANDLE`, `OVERLAY_FS` | **no** | No containers, no systemd |
| `DEVMEM`, `KEXEC` | **no** | |
| `MTK_WATCHDOG`, `MTK_WD_KICKER` | yes | The kernel feeds the watchdog itself; confirmed, our `init` ignores it |
| ext2/3/4, vfat | yes | |
| Device tree | appended to the kernel image | No separate dtb to manage |

## Getting into each mode
- **Fastboot:** run `tools/venv/bin/python scripts/enter_fastboot.py`, then plug in
  the powered-off phone. Or `adb reboot bootloader` from Android.
- **Buttons:** Volume Up + Power should open a boot menu, but the user never got it
  to appear. Holding Power resets the phone over and over.
- **Recovery:** `fastboot oem reboot-recovery`. Works.
- Every start shows an "Orange State" warning for 5 seconds.
- `lk` decides the mode at `0x1f04` (load address `0x81e00000`). It checks, in order:
  crash, preloader request, the fastboot flag, the recovery flag, `boot-recovery` in
  `para`, buttons. The two flags are in the clock, see [Clock](#clock).
- A watchdog restart counts as a crash, a software restart doesn't. After a crash `lk`
  skips all other checks, writes a dump to `expdb` and starts Android.
- **Unless** RAM at `0x83ff0000` holds `00 45 4c 46`. Then `lk` thinks the kernel has
  saved a dump already, and carries on with the other checks. RAM survives the restart.
  `kernel/launcher.S` writes those bytes, so with the note in `para` our system comes back
  by itself. An image that keeps crashing restarts for ever instead of ending in Android;
  `scripts/try_kernel.py` can catch it at any restart.
- **Out of Android without touching the phone:** the stock kernel accepts a USB keyboard
  and touchscreen from the laptop (Android Open Accessory 2, requests 51 and 54 to 57),
  also with USB debugging off. Hold the power key (consumer usage `0x30`) for 1.5 seconds,
  tap Restart, choose OK with the arrow and Enter keys, and have `scripts/try_kernel.py`
  waiting. Done once, on 2027-01-01, watching the screen with the webcam. The note in
  `para` survived that visit to Android.
- The preloader accepts memory reads and writes over USB (`scripts/preloader.py`).
- `fastboot boot` is accepted but restarts the phone, even with the stock image.
- Fastboot refuses to flash below 3.5 V, and `lk` charges only up to 3.45 V. If the
  phone gets stuck there: `scripts/charge_from_laptop.py`.
- Touch panel kind: `HSD-915`, called `a` in `kernel/parts/touch.dtsi`.
- Android puts the stock recovery back each time it starts
  (`/system/bin/install-recovery.sh`), so our image is lost once Android boots.

## Our system
Runs from `recovery` since 2026-12-31. The shell starts about 5 seconds after the
kernel does, as root, and uses about 24 MB of the 1969 MB RAM.

- Put it on the phone, from fastboot: `fastboot flash recovery
  build/maphone-recovery.img`, then `fastboot oem reboot-recovery`
- Shell: `tools/venv/bin/pyserial-miniterm --raw /dev/ttyACM0` (Ctrl+] quits)
- One command: `tools/venv/bin/python scripts/run_on_phone.py 'uname -a'`
- USB ID `0e8d:2007`, name "maphone". The laptop's udev rules must cover USB and tty
- The screen keeps showing the bootloader's orange message until something draws
- Build a program: `zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os
  -s -o build/tap src/tap.c`. Send it into RAM: `tools/venv/bin/python
  scripts/push_to_phone.py build/tap /tmp/tap`
- Only one program at a time can use the serial port, so quit miniterm first

### Network over USB
The phone is also a network card (CDC NCM) for the laptop, next to the serial port.

| | |
|---|---|
| Phone | `usb0`, `10.213.77.1/30`, MAC `02:a3:0a:58:00:01` |
| Laptop | `10.213.77.2`, by DHCP, MAC `02:a3:0a:58:00:02`. NetworkManager brings it up by itself |

- The MAC addresses are made up and fixed. The laptop names the interface after the USB
  port, like `enp0s20f0u4i2`, so it keeps its name in the same port.
- DHCP gives no router and no DNS server, so the laptop's internet stays where it was.
- **Login:** `nc -t 10.213.77.1 23`, or any telnet program. Root, no password. Only the
  laptop at the other end of the cable can connect: not other networks the phone joins, and
  not hosts behind the laptop. `src/usb_login.c` sees to that. Other servers started on
  the phone are **not** protected this way, also if they listen on `10.213.77.1` only.
- **Files:** `scripts/push_to_phone.py` uses the network if it is there. By hand, from the
  phone: run `nc -l -s 10.213.77.1 -p 7000 </tmp/file` there and
  `nc -d 10.213.77.1 7000 >file` on the laptop.
- If the USB controller refuses the network card, `init` carries on with serial alone.
- Endpoints: the controller has seven in each direction. We use four IN and two OUT. The
  two OUT ones that have room for two packets are both taken, so a third function that
  receives much would be slow.

**Internet for the phone.** Not tried. On the laptop, until it restarts:

```sh
sudo sysctl net.ipv4.ip_forward=1
sudo nft add table ip maphone
sudo nft add chain ip maphone nat '{ type nat hook postrouting priority srcnat; }'
sudo nft add rule ip maphone nat ip saddr 10.213.77.1 ip daddr != 10.213.77.2 masquerade
```

On the phone, with any DNS server:

```sh
ip route add default via 10.213.77.2
echo nameserver 9.9.9.9 >/etc/resolv.conf
```

To undo: `sudo nft delete table ip maphone`, `sudo sysctl net.ipv4.ip_forward=0` (if it was
0 before), and `ip route del default` on the phone. If nothing gets through, a firewall on
the laptop is probably blocking forwarded traffic.

### Screen and touch
- `fb0` shows 540x1132 pixels, 32 bits each, 2176 bytes per line. It reports red at
  bit 0, green at 8, blue at 16 and alpha at 24
- The bootloader reports the framebuffer at `0xbf500000`, 11 MB, already running
- Set `/sys/class/leds/lcd-backlight/brightness` (0-255) for the backlight
- Touch is `mtk-tpd`, in screen pixels (0-540, 0-1132). Each report lists every
  finger, ending with `SYN_MT_REPORT`, then `SYN_REPORT`
- Buttons all arrive on `mtk-kpd`. Volume Up (115) comes through the chip's keypad
  circuit; Volume Down (114) and Power (116) come through the power chip
- All 30 `mmcblk0*` nodes are marked read-only. The battery charges
- The Wi-Fi nodes (`stpwmt`, `wmtdetect`) are missing without Android's setup

### Touch controller
GSL968 at I2C address `0x40`. From the stock driver, the controller's own firmware (SPARC
code) and measurements on the phone.

- Interrupt: GPIO 5, external interrupt 5, rising edge. The device tree says falling, but the
  stock driver overrides it. The line rests low; each report is a 0.9 ms pulse, one every
  16.8 ms while a finger is down.
- After the last finger is lifted come exactly 5 more reports with zero fingers, then nothing.
  The stock driver has no other way to notice a lift, and needs 2 of the 5.
- After a start the controller sends 6 pulses by itself, the first after 0.3 seconds.
- GPIO 34 low holds it in reset. It doesn't answer then, but keeps its firmware for at least
  20 ms.

| Register | Meaning |
|---|---|
| `0x80` | Number of fingers in byte 0, number of the scan in bytes 2 and 3, then 4 bytes per finger. All zero some time after a lift |
| `0xb0` | `0x5a5a5a5a` while the firmware is loaded |
| `0xb4` | Counter, about 238 per second while the firmware runs |
| `0xbc` | `0x5a5a` and a number in the low bits after a crash. The line then pulses 900 times a second |
| `0xf0` | Page of the memory shown at `0x00` to `0x7f`. Read each address twice; the first try fails |

The stock driver looks at `0xb0`, `0xb4` and `0xbc` every 2 seconds, and if one is wrong
switches the supply off and on and loads the firmware again. It also smooths the
coordinates, merges fingers that are close together, ignores a new finger for the first 2
reports, and has gestures. Ours has none of these.

## Memory
2 GB from `0x80000000` to the last address, in two halves that meet at `0xc0000000`. Our
system: 2016 MB in `free`; Android: 1969 MB.

| Area | Size | Who uses it | On our system |
|---|---|---|---|
| `0x83f00000` | 64 KB | Stock kernel's crash log (`ram_console`) | Free |
| `0x83f10000` | 896 KB | Stock kernel's `pstore` | Our crash log in the first 64 KB, rest free |
| `0x83ff0000` | 64 KB | Stock kernel's crash dump, which `lk` looks for | First 4 KB kept for our crash mark |
| `0x84000000` | 1 MB | RAM disk, put there by `lk` | Free once unpacked |
| `0x8e000000` | 84 KB | Device tree from `lk` | Free, we have our own |
| `0xbf500000` | 11 MB | Three pictures from `lk`. The display reads them all the time | First 3 MB reserved, for the one we use. `kernel/launcher.S` switches the others off; the display's registers show they are |
| `0xefa00000` | 4 MB | Secure monitor (TrustKernel's TEE) | **Reserved.** The memory controller refuses Linux |
| `0xefe00000` | 2 MB | Probably for passing data to the secure monitor | Reserved, to be safe. Not protected |
| `0xfffff000` | 4 KB | | Left out, see below |
| Anywhere | 24 MB | Modem. The stock kernel picks the place | Not reserved: the modem is off |
| Anywhere | 2 MB | Wi-Fi, Bluetooth, GPS. The same | Not reserved: they are off |

- **Where this comes from:** `lk` writes what the preloader and it have reserved into the
  device tree it hands over, at `0x8e000000`. We read that on the phone. There are only two
  entries, the secure monitor and the pictures. The rest is from the stock device tree.
- **Protection** is in the memory controller, from `0x10205160`. Area 0 is the secure
  monitor's, and locked. Area 7 covers all memory and refuses two groups of hardware,
  probably the modem's. Look there first when the modem or Wi-Fi can't reach its memory.
- **Rest of the 2048 MB:** 16 MB for the kernel's list of pages, 9 MB reserved above, and
  6 MB for the kernel and its tables.
- **The last 4 KB:** with memory up to exactly 4 GB, Linux 7.4 rounds an address up to 0,
  frees memory from there and crashes before it can log anything.
- **DMA:** USB and storage reach all of it: 1400 MB from storage and 400 MB over the
  network, both in memory together, arrived intact. I2C should too, by its 32-bit addresses.
- **The two extra pictures:** if the display never signals the end of a frame, the launcher
  leaves them on. Then the screen would show whatever else is in that memory. Only
  reading, so nothing gets damaged. Never seen.

`/proc/iomem`, memory only:

```
80000000-bf4fffff : System RAM
  80008000-804fffff : Kernel code
  80600000-806b585b : Kernel data
bf500000-bf7595ff : simplefb
bf800000-ef9fffff : System RAM
f0000000-ffffefff : System RAM
```

**How the kernel reaches it.** A 32-bit kernel shares 4 GB of addresses with the running
program.

| | Memory used | Largest program | |
|---|---|---|---|
| 3 GB for programs, as before | 760 MB | 3 GB | |
| The same with `HIGHMEM` | All | 3 GB | The kernel maps memory in and out as needed, and its own data must fit in 760 MB. Linux's developers want to drop it |
| 2 GB each | 1792 MB | 2 GB | |
| **1 GB for programs** (`VMSPLIT_1G`) | All | 1 GB (1008 MB) | Nothing to map. Starting a program copies a slightly larger table |

We use the last one. Several programs together can still use everything. If one ever needs
more than 1 GB, look for `VMSPLIT_2G_OPT` (1.75 GB for programs, all memory): proposed for
ARM, not in Linux 7.4. Plans for `HIGHMEM`:
[slides from 2025](https://lpc.events/event/19/contributions/2261/attachments/1823/3963/Highmem%20deprecation%20planning-1.pdf).

## SD card slot
The second storage controller (MSDC1, `0x11130000`, interrupt SPI 39). The eMMC is on the
first (MSDC0, `0x11120000`).

| | |
|---|---|
| Pins | GPIO 52 clock, 53 command, 54 to 57 data 3 to 0, all function 1. Drive level 3 of 7 |
| Supplies | `vmch` for the card, `vmc` for the signals. Both are at 3.3 V and on when the bootloader is done. Android uses 3.3 V too, and 1.8 V on `vmc` for fast cards |
| Clock | Gate bit 18 at `0x10000024`, source in bits 22:20 of `0x10000000`. The bootloader leaves it on, at 26 MHz; Android and we use 188 MHz |
| Detect switch | GPIO 3, low with a card, says the device tree. **Maybe not connected** |

- **The bootloader leaves the pins cut off:** while bits 5:0 of `0x1001709c` are set, the
  controller can read the pins, but its clock and commands never come out. Cleared by writing
  `0x3f` to `0x100170a4`, as the stock driver does. The eMMC has the same register at
  `0x100150a8`, already cleared.
- **Detection:** the stock overlay marks the slot "non-removable", so Android looks for a card
  only at start and ignores the switch. With an empty slot GPIO 3 follows whichever pull
  resistor is on, so either the switch is open or nothing is connected. Until someone looks
  with a card in, we ask for a card every second instead. That switches the supplies on for
  about a quarter of the time and takes 20 interrupts a second. To use the switch, see the
  comment in `kernel/parts/sdcard.dtsi`; its interrupt works.
- **Use:** the card is normally `mmcblk1` and the eMMC `mmcblk0`. With a card in at start it
  could be the other way round; `ls /sys/class/mmc_host/mmc1/mmc1:*/block` tells. The write
  protection goes by the controller, not the name.
  `mkdir -p /mnt; mount /dev/mmcblk1p1 /mnt`, and `umount /mnt` before taking it out.
- **Writing** is allowed if the controller is at `0x11130000` and its device tree node has
  `no-mmc` and no `non-removable`. Anything else only reads; `dmesg` shows which is which.

## Temperature
| | |
|---|---|
| Thermal controller | `0x1100d000`, interrupt SPI 37, clock gate bit 1 at `0x10000024` |
| ADC it uses | `0x11003000`, channel 11, gate bit 30. Gates 5 and 15 have "AUXADC" in their name but made no difference |
| Sensors | Three on the chip, chosen through `0x10018604`. Bits 7:6 of `0x10018600` must be 0 |
| Calibration | Fuses at `0x10009194` to `0x1000919c`. This chip is calibrated |
| Android's processor limits | 62 °C slow down, 100 °C shut down, 117 °C restart by the watchdog circuit |
| Android's battery limit | 60 °C restart |

- The controller starts and reads channel 11 by itself. Other users of the ADC must leave
  that channel alone; the vendor's code shares it that way, without a lock.
- The limits are in `/vendor/etc/.tp/thermal.conf`. It is scrambled: each character is
  moved up by its position in the line modulo 10, within the 91 characters from space on.
  The 117 and 100 are also the first two built into the stock kernel.

## Movement, light and proximity
On I2C bus 2 (pins 60 and 63). Run `sensors` on the phone to watch them live.

| | Accelerometer | Light and proximity |
|---|---|---|
| Chip | QMA6981, ID `0xb0` | STK3311-X, ID `0x12`, version `0xc3` |
| Address | `0x12` | `0x48` |
| Interrupt | None | External interrupt 6, pin 6, active low, for proximity only |
| Driver | `qma6981`, ours | `stk3310` |

- Android can also drive an STK8BAxx accelerometer (`0x18`) and an EPL259x light sensor
  (`0x49`). Neither answers on this phone.
- Android switches no supply for them. Neither do we.
- **Axes**, after `in_accel_mount_matrix`, as in Android: a side that points up reads
  +9.8 m/s². X is the right edge, Y the top, Z the screen.
- The accelerometer stays at ±4 g, as in Android: steps of 0.08 m/s².
- **Light:** Android's table gives 1.1 lux per step, eleven times the bare chip, because of
  the dark glass. Not checked with a light meter.
- **Proximity:** 5 or 6 with nothing near. Android calls 70 above the resting value "near"
  and 20 above it "far again". Its last settings were still in the chip: 70 and 20.
- The light chip keeps its settings through restarts. Proximity interrupts need
  `events/in_proximity_thresh_rising_value` and `..._falling_value` set first. The names are
  under `/sys/bus/iio/devices`; find the device by its `name`, the numbers can change.

## Torch
The LED on the back, driven by an SGM3785
([data sheet](https://www.sg-micro.com/product/SGM3785)). Our driver is `sgm3785`.

| Pin | Chip's input | |
|---|---|---|
| GPIO 16 | `ENF` | High for the camera flash. We hold it low |
| GPIO 8, function 2 | `ENM` | First PWM output, controller at `0x11008000`. High for 5 ms starts the torch, then the PWM sets the brightness. Low for 5 ms switches it off |

- **Where this comes from:** the stock overlay and the stock driver agree on the pins, and
  nothing else in the stock device tree uses them. The kind of chip is from the stock
  kernel; nothing on the phone can confirm it, but it behaves as the data sheet says.
- **Use:** `torch [1-3] [SECONDS]` on the phone. It goes off when the program ends, also
  after `kill -9`. Writing to `/sys/class/leds/white:torch/brightness` instead leaves it on
  until someone writes 0. Run one `torch` at a time: the first to end switches off both.
- **Levels** are 10, 20 and 30 % of the torch current, which a resistor sets. Android uses
  30 %, so the driver refuses more. Each start begins with 6 ms at 100 %, as in Android. The
  current in milliamps is not known.
- **Flash:** Android uses 80 % of a second, higher current. The chip ends it after 0.6 to 0.8
  seconds by itself. Left out until there is a camera.
- **PWM frequency** is 18 kHz; the chip needs 15 to 200. The PWMs count at 68 MHz, half the
  bus clock.
- **When the kernel dies** the torch stays on until the restart: 5 seconds after a panic,
  up to 31 after a hang. The restart itself ends it.
- **At start** the bootloader sets `ENM` low, but `ENF` is high until our driver runs, as the
  driver's author reports; how that was read is not recorded. Filmed in the dark, that
  gives no light.
- There is no LED on the front: the stock kernel has its driver switched off, and its pins
  are empty in the device tree.

## Clock
In the power chip, registers `0x8000` to `0x803e` behind the PMIC wrapper. Keeps running
through restarts.

- Holds UTC. Year 0 is 1968: the preloader, `lk`, the stock kernel and ours all agree, so
  Android shows the time we set, in its own time zone. Android itself resets any date after
  2038-01-19 to 2010-01-01.
- Set it: `tools/venv/bin/python scripts/set_clock.py`. `scripts/try_kernel.py` does so too.
- The preloader sets it to 2018-01-01 when it thinks the clock has stopped. mtkclient's
  helper causes that every time, so `scripts/read_ram.py`, and any crash caught by
  `try_kernel.py`, resets the clock.
- It is surrounded by other data. Only change these bits on purpose:

  | Register | |
  |---|---|
  | `0x802c` | Bit 4 start recovery, 6 skip the power key, 7 switch on at a set time, 13 fastboot, 14 charging screen |
  | `0x802e`, `0x8030`, `0x8032` | The time to switch on, and a few flags |
  | `0x801c`, bits 14:8 | Android's battery level in percent |

- The recovery flag is no use after a crash: `lk` reads it after its crash check, like the
  note in `para`. `lk` clears it on the same start, and clears the fastboot flag when it
  enters fastboot. Read from the disassembly, not tried.

## Boot images
Read from the backup. `boot` and `recovery` hold the same kernel, byte for byte.

- Android boot image, header version 0, 2048-byte pages, no separate device tree
- Addresses: kernel `0x80008000`, RAM disk `0x84000000`, tags `0x8e000000`
- Command line: `bootopt=64S3,32S1,32S1 buildvariant=user`
- A 256-byte signature follows the image. Ours has none, so it needs the unlock
- If our `init` exits, the kernel panics and restarts after 1 second

## USB serial recipe
From MediaTek's factory mode, `/vendor/etc/init/hw/meta_init.rc`. Write under
`/sys/class/android_usb/android0/`: `enable` 0, `idVendor` 0e8d, `idProduct` 2007,
`f_acm/instances` 1, `functions` acm, `bDeviceClass` 02, `enable` 1. Android also
writes 1 to `/sys/module/musb_hdrc/parameters/kernel_init_done` early on.

## Hardware interfaces
| Part | Interface |
|---|---|
| Screen | `/dev/graphics/fb0` (29:0), `/dev/fb0` in our system; virtual size 544x3396, 32-bit, stride 2176, so probably three buffers; panel driver `hct_st7703_dsi_vdo_qhd_ivo_55_dzx` |
| GPU | Mali-400 MP2, `/dev/mali` |
| Headset detect | `event0` (`ACCDET`) |
| Buttons | `event1` (`mtk-kpd`) |
| Touch | `event3` (`mtk-tpd`); config selects GSL968 |
| USB serial (phone side) | `/dev/ttyGS0` (234:0 under Android; the major may be dynamic, so check `/proc/devices`) |
| UART | `ttyMT0` (204:209), `ttyMT1`; default cmdline names `ttyMT3,921600n1` |
| Wi-Fi / Bluetooth / GPS | `CONSYS_6580`, via `/dev/stpwmt`, `/dev/wmtdetect`, `/dev/wmtWifi` |

Wi-Fi probably needs `/vendor/firmware/{ROMv2_lm_patch_1_*_hdr.bin,WIFI_RAM_CODE_6580,WMT_SOC.cfg}`
and the vendor programs `wmt_loader` and `wmt_launcher`.

## Partitions
eMMC `mmcblk0`, 15,267,840 KiB. By-name links are in
`/dev/block/platform/mtk-msdc.0/11120000.msdc0/by-name/`.

| Name | Device | Size | Notes |
|---|---|---|---|
| preloader_a, preloader_b | boot0, boot1 | 4 MB each | First-stage loader. **Never touch** |
| proinfo | p1 | 3 MB | Device-specific |
| nvram | p2 | 5 MB | IMEI and radio calibration. **Irreplaceable** |
| protect1, protect2 | p3, p4 | 10 MB each | Radio data. **Irreplaceable** |
| seccfg | p5 | 256 KB | Bootloader lock state |
| lk | p6 | 384 KB | Bootloader. **Never touch** |
| boot | p7 | 16 MB | Stock kernel + ramdisk |
| recovery | p8 | 16 MB | **Where our system goes** |
| para | p9 | 512 KB | |
| logo | p10 | 8 MB | |
| odmdtbo | p11 | 16 MB | |
| expdb | p12 | 10 MB | |
| vendor | p13 | 512 MB | Firmware and vendor programs |
| frp | p14 | 1 MB | Android account lock |
| tee1, tee2 | p15, p16 | 5 MB each | |
| nvdata | p17 | 32 MB | Radio data. **Irreplaceable** |
| metadata | p18 | 37 MB | |
| oemkeystore, secro, keystore | p19-p21 | 2, 6, 8 MB | |
| system | p22 | 1.8 GB | Android |
| cache | p23 | 256 MB | |
| userdata | p24 | 11.8 GB | Nothing worth keeping |
| sdrpmb, flashinfo | p25, p26 | 24, 16 MB | |

Blank in the backup: `preloader_b`, `seccfg` (both blank in two reads), `expdb`,
`metadata`, `oemkeystore` and `keystore`.

## Download modes
Two programs on the phone can talk to mtkclient over USB before Android starts.
Read from mtkclient's source at `f591dcff`. Preloader mode was used for the backup
on 2026-12-31 and worked first time with no buttons; the screen stays black. BROM
mode has not been tried.

| | Preloader mode (use this) | BROM mode (fallback) |
|---|---|---|
| What answers | First-stage loader, on flash | Boot ROM, fixed in the chip |
| How to enter | Phone off, no buttons, plug in | Phone off, hold a volume button, plug in |
| USB ID | `0e8d:2000` and similar | `0e8d:0003` |
| RAM | Already set up by the preloader | mtkclient must supply RAM settings |

- In BROM mode mtkclient takes the RAM settings from the phone's own preloader if
  it can, or else from another phone's preloader with the same memory chip.
  Preloader mode avoids that.
- mtkclient doesn't say which volume button this model needs.
- The phone reports secure boot (`sbc`), `sla` and `daa` all off, so mtkclient
  loads its helper directly and needs no exploit. This is separate from the
  Android bootloader lock, which is still on.
- Reads run at about 2.4 MB/s.
- MT6580 (`0x6580`) uses the "legacy" protocol and the helper in `MTK_DA_V5.bin`.
  The MT6580 exploit doesn't need the patched laptop kernel in the README.

## Known fault: damaged data on flash
- The Play services APK fails its own zip CRC check (`classes2.dex`). Two reads
  gave the same hash, so the damage is stored, not a flaky read.
- Gboard's APK is intact, but Android's compiler aborts reading its saved
  compiled data, so that is probably damaged too.
- Both apps crash in a loop. Likely cause: flash losing charge while unpowered
  since about 2021. That is a guess.
- `/system/usr/srec/en-US/pumpkin.mmap`, 7.7 MB of it from `0x31d3c000` in `system`, reads
  differently from our backup. It gives the same every time, also on the 512 MB kernel.
  The rest of the first 1400 MB matches. Not known which of the two is right.
- Consequence: read important partitions twice and compare, and don't rely on
  the flash more than we need to.

## Outside references
- [postmarketOS: MT6580](https://wiki.postmarketos.org/wiki/MediaTek_MT6580M).
  Mainline is partial; Wi-Fi, Bluetooth, modem and suspend are listed as broken.
- [MT6580 3.18 kernel source from a Wiko Lenny 3](https://www.github.com/docs007/MT6580-Kernel-3.18).
  No A30 source found. Not tried.
- Kernel source, looked up on 2026-12-31, nothing built or tried:
  - No official A30 source found. The build path in our kernel is
    `/code/code/hct_6580_o/03/kernel-3.18`, so a company called HCT probably built it.
  - Closest: [obraxys/kernel_3.18.79](https://github.com/obraxys/kernel_3.18.79),
    same version and same `k80_bsp` base. 480 of its 501 default settings match our
    phone. It lacks our screen (`hct_st7703_dsi_vdo_qhd_ivo_55_dzx`) and touch
    (`GSL968`) drivers.
  - [bv9100/android_kernel_blackview_mt6765](https://github.com/bv9100/android_kernel_blackview_mt6765),
    unofficial and for another Blackview phone, has a `GSL968` driver and an HCT
    driver for a different ST7703 screen.
- [mtkclient](https://github.com/bkerler/mtkclient). Supports MT6580 in its source.
  Its device list names only one MT6580 phone, the Wiko Lenny 4.
