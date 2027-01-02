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
  to appear.
- **Holding Power** restarts the phone, also when it hangs. The screen goes dark at once, because a
  press switches it off; the restart comes several seconds later. So keep holding until "Orange State"
  shows. Holding on after that restarts it again and again.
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
  by itself. An image that crashes before `/init` runs restarts for ever instead of ending in Android;
  `scripts/try_kernel.py` can catch it at any restart. Later crashes: [below](#after-a-crash).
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
- **Login:** `nc -t 10.213.77.1 23`, or any telnet program. Root, no password. A shell in
  [Alpine](#alpine) if that runs, else in our own system. Only the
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

**Internet for the phone.** For `apk` and `wget`, without root on the laptop: run `scripts/share_internet.py`
there, and on the phone

```sh
export http_proxy=http://10.213.77.2:3128 https_proxy=http://10.213.77.2:3128
```

It is a small web proxy that serves only the phone. It goes to ports 80 and 443 on the public internet, not to the
laptop itself or its network. For everything else, the real thing. Tried on 2027-01-01: ping, names, and 10 MB in 1.5 seconds. BusyBox's
`wget` doesn't check certificates. On the laptop, until it restarts:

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

**Starting without the cable.** The USB PHY can't measure by itself whether a cable is in. The bootloader
forces that value, but only if it starts with a cable. So after a start without one, USB stayed dead until
the next restart. `mediatek,force-vbus` in our device tree now does it always. To test that without
pulling the cable, build with `COLD_USB=1`: the launcher then leaves the PHY as the bootloader does
without a cable.

### Screen and touch
- `fb0` shows 540x1132 pixels, 32 bits each, 2176 bytes per line. It reports red at
  bit 0, green at 8, blue at 16 and alpha at 24
- The bootloader reports the framebuffer at `0xbf500000`, 11 MB, already running
- Set `/sys/class/leds/lcd-backlight/brightness` (0-255) for the backlight
- Touch is `mtk-tpd`, in screen pixels (0-540, 0-1132). Each report lists every
  finger, ending with `SYN_MT_REPORT`, then `SYN_REPORT`
- Buttons all arrive on `mtk-kpd`. Volume Up (115) comes through the chip's keypad
  circuit; Volume Down (114) and Power (116) come through the power chip
- All 30 `mmcblk0*` nodes are marked read-only on the stock kernel. The battery charges
- The Wi-Fi nodes (`stpwmt`, `wmtdetect`) are missing without Android's setup

### Display
Linux 7.4, `kernel/parts/display.dtsi`. The facts are from the stock kernel and `lk` (both
have the same panel table), the vendor's source, and the registers as the bootloader leaves
them.

- **Path:** RDMA reads the picture from memory and hands it to DSI, which sends it to the
  panel. The bootloader uses a longer one: OVL, COLOR, CCORR, AAL, GAMMA, DITHER, RDMA, DSI.
  We need none of those extras for one picture that fills the screen.
- **Relatives:** the display is nearly the one in MT8167, so Linux's tables for that one fit,
  with these differences: the PWM is bit 17 in the mutex (MT8167: 1), DSI's command
  queue is at `0x200` and the MIPI transmitter is set up as in MT8173, RDMA is as in MT2701.
- **Panel:** ST7703 controller, 540x1132, 65x116 mm, three lanes at 524 Mbit/s, 60.07 pictures
  a second (the bootloader: 59.94). Reset is GPIO 70, low resets. GPIO 15 switches its 1.8 V
  on and GPIO 10 its 2.8 V. Neither can be adjusted. Android never turns them off, so we don't
  either. No bias chip is involved.
- **Taking over:** nothing is touched until all parts of the driver are there. Then the light
  goes off, DSI stops at the end of a frame, and the panel starts afresh. The screen is dark
  for about 0.4 seconds.
- **Off:** light off, panel in sleep mode and reset, then all display clocks and the PLL stop.
  Takes 0.2 seconds, and on again 0.4, mostly the panel's own waiting times.
- **Mutex:** tells the blocks when a frame starts. They only take new settings then. Without
  the PWM's bit in it, the brightness register changes but the light doesn't.
- `smi_mm` and the display's power domain stay on. Without that clock, reading a display
  register hangs the processor (tried). Both off would save another 1 mA or so.
- Programs: `/sys/class/graphics/fb0/blank` (4 off, 0 on) or DRM on `/dev/dri/card0`.
  While a program has the screen through DRM, `blank` is ignored without an error; `screen off`
  then switches only the light.
  `/dev/fb0` has 2160 bytes per line, without the driver 2176.
- On a text console any key wakes the screen; Linux does that itself.
- Not done: the vendor asks the panel now and then if it is still well (register `0x09`
  should say `0x80`) and restarts it if not.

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
| `0x83f10000` | 896 KB | Stock kernel's `pstore` | Our crash log in the first 64 KB, then 4 KB for [how far a start got](#after-a-crash), rest free |
| `0x83ff0000` | 64 KB | Stock kernel's crash dump, which `lk` looks for | First 4 KB kept for our crash mark |
| `0x84000000` | 1 MB | RAM disk, put there by `lk` | Free once unpacked |
| `0x8e000000` | 84 KB | Device tree from `lk` | Free, we have our own |
| `0xbf500000` | 11 MB | Three pictures from `lk`. The display reads them until our driver takes over | First 3 MB reserved, for the one we use until then, or for good if the driver fails. `kernel/launcher.S` switches the others off; the display's registers show they are |
| `0xefa00000` | 4 MB | Secure monitor (TrustKernel's TEE) | **Reserved.** The memory controller refuses Linux |
| `0xefe00000` | 2 MB | Probably for passing data to the secure monitor | Reserved, to be safe. Not protected |
| `0xfffff000` | 4 KB | | Left out, see below |
| Anywhere | 24 MB | Modem. The stock kernel picks the place | Not reserved: the modem is off |
| Anywhere | 2 MB | Wi-Fi, Bluetooth, GPS. The same | Not reserved: they are off |

- **Where this comes from:** `lk` writes what the preloader and it have reserved into the
  device tree it hands over, at `0x8e000000`. We read that on the phone. There are only two
  entries, the secure monitor and the pictures. The rest is from the stock device tree.
- **Protection** is in the memory controller, from `0x10205160`. Area 0 is the secure
  monitor's, and locked. Area 7 covers all memory and refuses two groups of hardware: the
  radio block (group 2), and group 1, probably the modem. Lower areas win, so
  the radio driver opens its memory with area 6; stock does that for a quarter of it.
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
bf500000-bf7595ff : simplefb            (gone once the screen driver runs)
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
| Android's processor limits | 62 °C slow down, 100 °C shut down, 117 °C restart by the watchdog circuit, see [below](#restart-by-hardware) |
| Android's battery limit | 60 °C restart |

- The controller starts and reads channel 11 by itself. Other users of the ADC must leave
  that channel alone; the vendor's code shares it that way, without a lock.
- The limits are in `/vendor/etc/.tp/thermal.conf`. It is scrambled: each character is
  moved up by its position in the line modulo 10, within the 91 characters from space on.
  The 117 and 100 are also the first two built into the stock kernel.

### Restart by hardware
The thermal controller compares every sample with a limit by itself, and asks the watchdog
circuit for a restart. No processor core is needed for that.

| | |
|---|---|
| Limit | `0x1100d0cc`, a raw reading. Hotter means a **lower** reading, 0.122 °C per step |
| Limit for 117 °C on this phone | 2771. Our formula and the vendor's agree |
| What is compared | Bits 17:16 of `0x1100d0c0`: 1 is the hottest of the three sensors, 2 is the one chosen in bits 19:18. The vendor uses 2 with the first sensor, we use 1 |
| On | Bit 31 of `0x1100d00c`. It fires from one sample below the limit; there is one every 20 ms |
| Watchdog's side | Bit 18 of `0x10007030` allows it (off after a start), key `0x33000000`. Bit 18 of `0x10007034` must stay 0, or it is only an interrupt, key `0x44000000` |

- The controller's status register, `0x1100d010`, stays 0 here. So the request can't be seen
  without letting it restart the phone.
- For suspend, later: take bit 31 away before the sensors are switched off (bits 7:6 of
  `0x10018600`). The vendor's code says that they read very low then, which would restart the
  phone. Not tried.
- Under load on the processor the first sensor is the hottest, by 4 to 5 °C.
- **Why the phone restarted:** the preloader clears the watchdog's own status, but leaves a
  note in RAM at `0x83f00040`. It is a set of flags, put together from the status register. Seen: `0x1`, `0x2` and `0x20`.
  The others are read from the preloader's code (at `0x1342e` in `preloader_a`), and the names are those of `mt6580/mt_wdt.h` in the stock kernel's sources.

  | Flag | Bit of the status | Means |
  |---|---|---|
  | `0x1` | 31 | The watchdog ran out |
  | `0x2` | 30 | Restart by software, also after a panic |
  | `0x4` | 29 | The watchdog ran out, in the mode with an interrupt first |
  | `0x8` | 0 | Too hot, noticed by the power controller |
  | `0x10` | 1 | The power controller's own watchdog |
  | `0x20` | 18 | Too hot, straight from the thermal controller |
  | `0x40` | 19 | The debug system |
  | `0x80` | 28 | Security |

  Linux reuses that memory, so `kernel/launcher.S` reads it at the very
  start and puts it on the kernel's command line, as `maphone.reset=`.

## Processor speed and idle
Four Cortex-A7 cores that share one clock and one supply, so they always run at the same speed.

| | |
|---|---|
| Speeds | 334, 501, 667, 834 and 1001 MHz. Follows the load (`schedutil`) |
| State | `/sys/devices/system/cpu/cpufreq/policy0/`: `scaling_cur_freq`, `scaling_max_freq` to limit it |
| Supply | 1.15 V, `vproc`. Set by the bootloader, never changed by us |
| Clock | ARMPLL at 1001 MHz, then a divider. Only the divider changes |
| When hot | One step slower at a time from 62 °C, all limits off again below 60 °C |

- **Clock registers**, in `infracfg` at `0x10001000`. The use of each bit is from the vendor's
  3.18 source, and the stock kernel on this phone does the same.

  | Register | |
  |---|---|
  | `+0x000` bits 3:2 | Source: 0 = 26 MHz, 1 = ARMPLL, 2 = UNIVPLL, 3 = MAINPLL / 2 (750 MHz) |
  | `+0x008` bits 4:0 | Divider, behind the source. Bits 4:3: 1 = quarters, 2 = fifths, 3 = sixths. Bits 2:0: how many of them to drop. 8 = full speed |
  | `+0xa00` bits 2:0 | Gate for ARMPLL when idle, MAINPLL off, UNIVPLL off |
  | `+0x014` bit 0, `+0x010` bits 2:1 | Stop the clock while idle, two variants |

- **To change speed:** source to MAINPLL, set the divider, source back to ARMPLL. Linux's own
  timer comes from timer 6 at 13 MHz and doesn't notice.
- 167 and 250 MHz also work, but are left out. At the same voltage a slower core needs about
  as much energy for the same work, so below 334 MHz there is nothing to gain.

### More than 1001 MHz
Not done: **it needs a higher voltage.** The table in this phone's stock kernel, the only one
in it:

| MHz | Voltage |
|---|---|
| 1300 | 1.30625 V |
| 1209 | 1.225 V |
| 1105 | 1.19375 V |
| 1001 and below | 1.15 V |

What it would take, from the vendor's source and the stock kernel, none of it tried:

- **The supply is shared.** `vproc` is also the supply of the rest of the chip: the vendor's
  code for processor speed writes power chip register `0x220` and calls it "VCORE". The
  processor can't be raised alone.
- Voltage = 0.7 V + 6.25 mV x value. 1.15 V is 72, 1.30625 V is 97, which is also the vendor's
  upper limit. The vendor never goes below 1.15 V for a lower speed, so there is nothing to
  save in that direction either.
- **Order:** up: voltage first, wait 1 µs for each 12.5 mV plus 5 µs, then speed. Down: speed
  first, then voltage.
- ARMPLL itself has to change, in steps through the vendor's frequency hopping circuit
  (`mt_dfs_armpll`). Our kernel doesn't drive that circuit.
- The vendor also measures each chip at start ("PTP-OD") and adjusts the table between 1.15
  and 1.30625 V. Without that the full table values would have to be used.
- Heat: at 1001 MHz four busy cores reach about 50 °C. Speed and voltage together would make
  1300 MHz draw about 1.7 times as much (a calculation, not measured).

### Idle
- **What the cores do:** each waits for an interrupt (`WFI`). Once all four wait, the hardware
  stops their clock. The bootloader leaves that off; the vendor turns it on once at start, and
  so do we. The vendor has more such switches for the cache and the buses. They saved 1 to
  2 mA each at most, close to what we can measure, so they are left out.
- **What the vendor does beyond that:** two deeper states, "SODI" and "deep idle", which cut
  the processor's power. They are only used while a single core is on, and the vendor's "HPS"
  keeps taking cores away when there is little to do. There is no state for a single core
  that sleeps while others work.
- **Is it possible for us?** Probably, but not as a small step. It needs all of this:
  1. Cores that can be switched off while running. The core empties its cache, leaves the
     group and waits; another one cuts its power through the SPM, the chip's power
     controller. Each one reports to the secure monitor first, with `smc #0`:

     | Call | |
     |---|---|
     | `0xbf000103`, address, flag, core | Where a core starts when it comes back |
     | `0xbf000104`, 0, core, 0 | This core is about to go off |
     | `0xbf000105` | Repair for a fault in the processor (erratum 802022), after all cores were off |

     These are from the stock kernel's code. We have only ever used the start of a core.
  2. The vendor's small program for the SPM, which switches power and clocks while no core
     runs. It isn't ours to publish, and we have not looked at what it would need here.
  3. The screen off. It reads memory all the time while it is on.
  4. Another clock to wake up from, as the core's own timer stops.

  A mistake here looks like a random hang. What it would save is unknown.

### Power
Measured on the battery with charging stopped. Two states take turns, 2 to 3 seconds each,
several rounds, and the battery's voltage is compared. Its resistance, 0.300 Ω, comes from
switching the known charging current (327 mA gave 98.3 mV). Differences are good to about
1 mA between states; all of them may be off by the same 10% or so, as the charger's measuring
resistor is only known from the vendor's code. The total is not known, only differences.

"Before" is 1001 MHz all the time without the clock stop, as it was until now.

| | Screen on, 400 of 1023 | Screen dark |
|---|---|---|
| Idle, now against before | 14 mA less | 16 mA less |
| A little work, 10% busy | 8 mA less | 9 mA less |
| Four cores busy | 2 mA more | 2 mA more |

- "Dark" is the backlight at 0, with the panel still on.
- **Screen off**, idle, against the screen on with a dark picture:

  | Brightness before | Saved |
  |---|---|
  | 1023 | 340 mA |
  | 400 | 170 mA |
  | 0 | 77 mA |

  Those 77 mA are the panel, the display blocks and the PWM. The display's power
  domain would give 1.3 ± 0.2 mA more.
- For comparison: the backlight at 400 takes 95 mA, four busy cores at 1001 MHz about 105 mA
  more than idle.
- The 2 mA more with four busy cores: nothing differs there on purpose. The second of the two
  was always a little warmer, which is probably why.
- **At idle the clock stop does it, not the lower speed.** With it, idle takes the same at
  every speed. Without it, 334 MHz instead of 1001 would save 10 mA.
- **Four busy cores at lower speeds**, against idle: 106 mA at 1001 MHz, 89 at 834, 67 at 667,
  48 at 501, 29 at 334. The time the work takes grows about as much, so this saves heat, not
  battery.

`src/cpuspeed.c` measures the speed a core really has, see [build.md](build.md).

## Sleep
"Suspend to idle": programs are frozen, every device is switched off, and the four cores wait
with their clock stopped. Memory stays on, so everything is still there afterwards.

| | |
|---|---|
| Go to sleep | `suspend`, or `suspend 600` to wake after 10 minutes at the latest |
| By itself | 60 seconds after the screen went off, without a cable. `echo 0 >/etc/autosleep` switches that off until the next start, for example while something runs with the screen off. To keep another value, change `rootfs/etc/autosleep` and build again |
| What wakes it | Power button, plugging the cable in or out, an alarm (`/sys/class/rtc/rtc0/wakealarm`). Not the volume buttons, touch or a headset |
| The alarm | Is a time on the power chip's clock. Setting that clock later moves the alarm: an hour forward rings it an hour early |
| With a cable in | `autosleep` never sleeps, `suspend` only with a number of seconds: USB is off, so the laptop can't wake it |
| Waking | About 0.3 seconds. USB needs up to 2 more until the shell is back |

- **Charging stops.** The power chip only charges while the charger driver looks after it every
  second, and we don't want it to go on alone. Plugging in the cable wakes the phone, and it charges.
- **Music** goes on where it was. `autosleep` waits until the sound is over.
- **Downloads over Wi-Fi** keep the phone awake too, see [radio.md](radio.md#using-wi-fi).
- **The restart at 117 °C is off while asleep**, because the sensors are. It is on again
  by the time programs run, with the same limit.
- **The watchdog stays on.** The kernel feeds it, but only once all devices sleep and before the first
  one wakes. A driver that hangs on the way, or a core that hangs while asleep, restarts the phone into our
  system within about 30 seconds. So does a hang while waking.
- **If a device refuses**, everything wakes again and the phone goes on as before. `suspend` tries three
  times and then says so. If a button or the cable ended the attempt, it doesn't try again.
- `/sys/power/mem_sleep` only has `s2idle`, so `mem` and `freeze` in `/sys/power/state` are the same.

### Current while asleep
**About 43 mA, somewhere between 35 and 55.** From full that is roughly two days (40 to 60 hours) with the
vendor's 2130 mAh. Awake with the screen off it is about 27 mA more, so roughly 30 hours.

- **The difference to awake is measured well:** 27.1 ± 0.2 mA less than idle with the screen off and no USB
  connection, and 32.0 ± 0.2 less than with one. Asleep and awake in turns, charging stopped.
- **The total is an estimate.** The phone slept 40 minutes, charged for 20 with a known current, and slept
  another 40. The battery fell by 24 mV an hour asleep, and the charge lifted it by 29 to 36 mV. The
  vendor's table for the battery gives 45 mA for the same fall. Both use numbers we can't check: the
  charger's sense resistor and the battery's real capacity, after eight years.
- **All of it with the cable in** and charging stopped. Only a night without the cable shows the real value.


What was found on the way, each measured by sleeping with and without it in turns:

| Change | Saves |
|---|---|
| Modem off. The bootloader leaves its power on | 1.8 ± 0.2 mA, also awake |
| Memory controller, buses and USB slow down when idle | 0.7 ± 0.1 mA, 4.4 ± 0.5 awake |
| Buses and processor at 26 MHz, ARMPLL off | 2.7 ± 0.1 mA |
| UNIVPLL off. The bus to the power chip has to be on 26 MHz then, which it is from the start | 1.5 ± 0.1 mA |
| MAINPLL off | nothing, so it stays on |
| Supplies of USB, touch and the panel off | 0.1 mA at most, so they stay on |

| Register | |
|---|---|
| `0x1000000c` | Memory controller slows down when idle: `0x08001f8c`, then the same with bit 0 |
| `0x10000028`, bits 27:26, 11:10 | The same for peripherals and the main bus. `0x1000002c`: how long they wait first, and bit 0 for USB |
| `0x10006284` | The modem's power. Protect the bus first, bits 7, 6, 3 and 2 of `0x10001220` |
| PMIC `0x160`, `0x166` | Interrupts that are on. While asleep only 5 (Power), 10 (cable) and 20 (alarm) |
| PMIC `0x02`, bits 7:4 | Voltage above which a charger is refused. Set to 0 the chip reports "cable out", and back at 10 "cable in". Good for tests without hands |

### The deeper sleep
What is left is mostly a guess: memory and its own PLL, the power of four waiting cores, and a
core voltage of 1.15 V. The vendor switches nearly all of that off, in suspend to RAM. We don't, as
it needs the same things as the vendor's [idle states](#idle):
- switching off three cores and then the last one, with calls to the secure monitor,
- the vendor's program for the SPM, which puts memory into self-refresh and stops the 26 MHz crystal. It
  isn't ours to publish, and would have to come out of the stock kernel,
- a lower core voltage while asleep, which our rule about voltages forbids.

It is neither small nor safe: a mistake is a phone that doesn't wake up.

## Graphics chip
Mali-400 MP2, driven by Linux's `lima`. How to try it: [gpu.md](gpu.md).

| | |
|---|---|
| Parts | One geometry processor, two pixel processors, 64 KB cache, all "mali400 1.1" |
| Address | `0x13010000`, interrupts SPI 144 to 149: geometry, its MMU, pixel 0, its MMU, pixel 1, its MMU |
| Speeds | 107, 215, 300, 416 and 501 MHz. Follows the load |
| Supply | `vproc`, 1.15 V, shared with the whole chip. Never changed by us. The stock kernel's table has 1.15 V for all five, and no higher speed |
| Memory | All of it, through its own MMUs |
| State | `/sys/class/devfreq/13010000.gpu/` for the speed, `/sys/devices/platform/13010000.gpu/power/runtime_status` for on or off |
| When hot | Slower in steps from 62 °C, together with the processor |

- **Power domain "MFG"**, in the SPM at `0x10006000`: switch `+0x214`, state in bit 4 of `+0x60c`
  and `+0x610`. Its memories are bits 11:8 of the switch and report back in bits 15:12. Bit 5 of
  `0x10001220` blocks the bus while it is off. The bootloader leaves it off.
- **Off while unused.** `lima` lets go of the chip 0.2 seconds after the last job. Then the
  clock stops and the domain goes off.
- **Clock:** the mux is bits 13:8 of `0x10000004`.

  | Value | Source | MHz |
  |---|---|---|
  | `0x24` | MAINPLL / 14 | 107.25 |
  | `0x22` | MAINPLL / 7 | 214.5 |
  | `0x21` | MAINPLL / 5 | 300.3 |
  | `0x08` | UNIVPLL / 3, if bits 10:8 of `0x10000000` are 2. The bootloader leaves 4 there, which is 26 MHz | 416 |
  | `0x10` | MAINPLL / 3 | 500.5 |

  Two gates follow: bit 2 of `0x10000020` (set with `0x10000050`, clear with `0x10000080`), and bit 0 of
  `0x13000000` (`+4`, `+8`).
- **Reading a register at `0x13000000` or above hangs the processor while the domain is off**,
  says the vendor's source. We check the state first and have not tried it.
- **Number of pixel processors:** bits 17 and 18 of the fuse `0x10009040` are clear on this
  phone, which means two.
- The boot message `_opp_set_regulators: no regulator (mali) found` is harmless. We leave the
  supply out of the device tree, so that Linux can't change it.
- The screen and this chip are both "cards" in `/dev/dri`. So far the screen was always `card0`.

**Measured**

| | |
|---|---|
| Cube (`kmscube`) | 60 pictures a second, the screen's rate. Mostly at 107 MHz |
| Ten half transparent layers over the whole screen, at 107, 215, 300, 416 and 501 MHz | 10.5, 20.8, 28.8, 39.1 and 46.9 pictures a second. The last is 287 million pixels a second |
| Drawing at full speed, against idle | 97 mA more |
| Switched on but idle, against off | 1.5 mA more, so it is worth switching off |
| Phone idle with the screen off, against the system without this driver | 0.8 ± 0.2 mA less |

- The clock speeds were checked with the chip's own frequency meter.
- Current: same method as in [Power](#power). The 0.8 mA are mostly the eMMC's controller, which
  sleeps now when unused. Linux's `CONFIG_PM`, needed for the power domain, does that too. In the
  comparison the old state was set by hand on the new system.
- Temperature: 60.5 °C at most in 15 minutes with a light load on this chip and four cores testing
  memory. With both at full speed it reaches 62 °C and both slow down by a step or two.

## Sound
How to use it: [sound.md](sound.md). Two parts: the audio front end in the processor chip,
which moves samples between memory and a serial link, and the converters and small amplifiers
in the power chip, MT6350. On other MediaTek chips Linux has the same split, and our drivers
follow those.

| | |
|---|---|
| Front end | `0x11140000`, interrupt SPI 80. Clock: bits 29:27 of `0x10000000`, gate bit 25 of `0x10000024` (set with `0x10000054`, clear with `0x10000084`) |
| Link to the power chip | GPIO 26, 27 and 28, function 1. GPIO while silent |
| Loudspeaker | Headphone output of the power chip, then an amplifier on GPIO 4. Left channel only |
| Amplifier | Takes pulses like an AW8736, by the stock kernel's code. Three pulses, the stock setting, should limit it to 0.8 W. Linux's `aw8738` drives it |
| Earpiece | Its own output in the power chip. Left channel only |
| Microphones | One in the phone, first input of the power chip. The headset's is the second. The stock kernel's third input has nothing on it, as far as we know |
| Headset plug | GPIO 11, low when plugged in. Then the power chip's "ACCDET" looks for a microphone and buttons |
| Buttons | By voltage: below 90 mV play/pause, below 240 volume up, below 500 volume down. From the stock kernel |
| Rates | Playing 8 to 48 kHz, recording 8, 16, 32 and 48 kHz. 16 bit |

- **Most gain the stock system uses**, and the most our driver allows: +3 dB for the headphone
  output (steps of 2 from -5), +1 dB for the earpiece (steps of 2 from -21), -0.3 dB for the
  digital volume (register value `0xf74f`).
- **Android's filter for the loudspeaker** is in `nvdata`, `media/Audio_CompFlt`. Its first numbers
  look like: high-pass at 200 Hz, low-pass at 11 kHz, +3 dB at 1300 Hz and +2 dB at 1900 Hz.
  That is our reading of them.
- **The registers of the front end can't be written while bit 2 of `0x11140000` is set.** They keep their
  values, though.
- **Don't switch off the 26 MHz for the power chip's audio part** (bit 31 of `0x10006620`, once
  bits 27:24 say 1). The ADC that measures the battery runs from it. Without it, battery voltage,
  charging current and temperature stay at their last values for ever, without any
  error. The stock kernel switches it on for every measurement; we leave it on, as it always was.
- No supply is switched and no voltage changed for sound.
- While it crashes, restarts, or a program is killed, the amplifier goes off at once.
- The power chip can pretend to find a headset: register `0x792`, bits 4 and 5 on, and bits 9:8 as the
  comparators' answer (0 pressed button, 1 microphone, 3 nothing). GPIO 11's own pull-down, bit 4 of
  `0x10015000`, is strong enough to pretend that a plug is in.

**Measured**

With the phone's own microphone, and for the loudspeaker and earpiece also with the webcam's.
Levels are against the loudest the recording can hold. "Volume" is against full scale at 0 dB.

| | |
|---|---|
| Loudspeaker, 1000 Hz, volume -45 dB | -39.8 dB in the phone's microphone; -118 dB without the tone |
| Earpiece, 1000 Hz, volume -35 dB | -69 dB |
| Same tone on left or right only | Equal, within 0.1 dB, on both |
| All rates, playing and recording | 1000 Hz arrives as 1000 Hz, within 0.3 dB |
| Loudspeaker's harmonics at 1000 Hz | -47 dB against the tone at volume -40 dB, -30 at -30, -23 at -23 |
| The same at volume -40 dB for 400, 700 and 2000 Hz | -30, -37 and -62 dB |
| Earpiece's harmonics at 1000 Hz, volume -25 dB | -51 dB against the tone |
| Microphone's own noise | -67 dB at +12 dB gain, with a steady offset of 0.4% |
| Click when the amplifier goes on or off | 17 dB below a tone at volume -45 dB |

- The loudspeaker's harmonics stay the same with less microphone gain, so they are real. Low tones
  are worst, which fits the small speaker moving far. Nothing louder than volume -23 dB was tried,
  which is 26 dB below the most.
- **Current**, same method as in [Power](#power), sound that is too quiet to hear:

  | | |
  |---|---|
  | Silent, against the registers as they were before this driver | 0.2 ± 0.2 mA more |
  | Loudspeaker | 22 mA |
  | Earpiece | 4 mA |
  | Recording | 9 mA |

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

## Vibrator
A motor on the power chip's `VIBR` supply, switched through `/sys/class/leds/vibrator`. The
bootloader leaves the supply at 1.2 V. Android runs it at **3.0 V**, and so do we now, approved by the
user on 2027-01-01. Found in the phone's own files, not measured:

1. The vibrator's entry in `odmdtbo.bin` says `vib_vol = <6>`.
2. The stock driver (`vibr_power_set` at `0xc048a1a0`) writes that number into the power chip's
   field `0x418`. The stock table at `0xc0b5c0b8` has that field as bits 7:5 of register `0x544`.
3. The stock kernel's `vibr` supply uses the voltages at `0xc0b5bfb8`: 1.2, 1.3, 1.5, 1.8, 2.0, 2.8,
   3.0 and 3.3 V. Counting from 0, number 6 is 3.0 V.

Our regulator driver can't set any other value on it.

**Measured on 2027-01-02:** the kernel raises the supply from 1.2 to 3.0 V at the start and reads 3.0 V back. While the
motor runs, the accelerometer's readings spread about seven times as wide as at rest (3.7 to 4.0 against 0.5).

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
| GPU | Mali-400 MP2, `/dev/mali`. In our system `/dev/dri/renderD128`, see [Graphics chip](#graphics-chip) |
| Headset detect | `event0` (`ACCDET`). In our system the input device "Blackview A30 Headset", see [Sound](#sound) |
| Buttons | `event1` (`mtk-kpd`) |
| Touch | `event3` (`mtk-tpd`); config selects GSL968 |
| USB serial (phone side) | `/dev/ttyGS0` (234:0 under Android; the major may be dynamic, so check `/proc/devices`) |
| UART | `ttyMT0` (204:209), `ttyMT1`; default cmdline names `ttyMT3,921600n1` |
| Wi-Fi / Bluetooth / GPS | `CONSYS_6580`, via `/dev/stpwmt`, `/dev/wmtdetect`, `/dev/wmtWifi` |

Wi-Fi needs `/vendor/firmware/{ROMv2_lm_patch_1_*_hdr.bin,WIFI_RAM_CODE_6580}`. Its MAC address
and calibration are in `nvdata`, `/APCFG/APRDEB/WIFI`. The transmitters need 3.5 V, says a
fuse. See [radio.md](radio.md).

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
| userdata | p24 | 11.8 GB | Our files. See [below](#files-that-stay) |
| sdrpmb, flashinfo | p25, p26 | 24, 16 MB | |

Blank in the backup: `preloader_b`, `seccfg` (both blank in two reads), `expdb`,
`metadata`, `oemkeystore` and `keystore`.

In sectors of 512 bytes: the card has 30535680, `userdata` is 5718016 to 30452735. Right before
it ends `cache`, right after it starts `sdrpmb`.

The partition table is at the start of the chip, with a second copy in the last 1024 sectors. There the list of
partitions comes first, at sector 30534656, and its header is in the very last sector, 30535679. Usually
they are next to each other. Both copies were intact and said the same on 2027-01-02.

The chip is a Samsung `R821MB`, eMMC 5.0. On that day it reported the lowest level of wear (`life_time`
0x01 twice, `pre_eol_info` 0x01), no write protection in its CSD or EXT_CSD, the write cache off and reliable
writes available. After writing all of `userdata` once, the wear values were the same.

## Files that stay
Works on the phone since 2027-01-02. An image needs `userdata` in its list of parts
([build.md](build.md#4-the-kernel)).

`userdata` holds an ext4 file system at `/data`. `/root`, where the shell starts, is
`/data/home`. The system itself still runs from RAM, and nothing else there stays.

| | |
|---|---|
| `storage` | Says whether files stay, and if not, why |
| `storage format userdata` | **Wipes `userdata`** and sets it up. Needed once. Never happens by itself |
| `storage save` | Keep brightness, volume and the sleep settings. Also done at every clean restart |
| `storage stop`, `storage start` | Stop using it, and go on |
| `storage repair` | If the check at start gave up. Can lose files. Like formatting, it has to wait while that check runs |
| `reboot`, `poweroff` | Write everything, unmount, then restart or switch off. `reboot -f` does the same here |

- **If it is missing, damaged or doesn't answer**, the phone starts as before, with everything in
  RAM. The shell waits for the storage for at most 10 seconds.
- **After a crash** the file system's journal brings it back into order at the next start. What a
  program wrote in the last seconds is lost, unless it called `sync`.
- ext4 notices damage to its own lists, but **not to the contents of files**. This flash has
  damaged data before ([below](#known-fault-damaged-data-on-flash)), so keep a second copy of
  what matters. A pattern over all of `userdata` came back without a wrong byte on 2027-01-02, so no bad
  spot was found there.

### What keeps the rest of the chip safe
The chip also holds data that can't be replaced. So our kernel has a list of what may be sent to
it, and refuses anything else:

1. **In the storage driver**, for every command that the kernel sends
   (`drivers/mmc/host/mtk-sd-guard.h` in our patches). Programs can't send commands of their own in
   the finished image; in the test images they can, and those go through the same list. A write must lie inside `userdata` from
   its first to its last sector, and the chip is told its length before it starts. It is looked at twice: as a request,
   and again as what goes into the controller's registers.
2. **In the block layer**, for programs: every other partition and the whole disk are read only, and
   root can't change that. New or resized partitions don't help either.

Nothing is written at all unless the image asks for it, the partition table on the phone
has the same checksums as in the backup, and the chip has said since its last reset that its main
area is selected and that it counts in sectors.

- Never sent: erase and discard (they work in units that reach past the end of `userdata`), choosing
  another area such as the preloaders or RPMB, write protection, passwords, firmware updates,
  packed or queued writes, and any setting that outlives a reset.
- The chip's own write cache stays off. The block layer learns only once, at the start, whether there is
  a cache to flush, and one that came on later could lose data in a restart. This may cost some speed.
- After a sleep the kernel sets the chip up again, at the first access, and the same twelve commands are refused as at
  the start (`CMD6` for bytes 34, 161 and 33), with "Enabling HPI failed" and "Cache is supported, but failed to turn on" in `dmesg`.
  Measured: clock, width and mode are the same afterwards, and so is reading, 14.1 MB/s.
- So the preloaders can't be read through our kernel either. Use mtkclient.
- If resetting the chip after a fault fails, Linux wants to choose its area again, which is
  refused. The storage then stays away until the next restart.
- The controller itself can't be reached by programs: the kernel has no `/dev/mem`.
- `cat /sys/bus/platform/devices/11120000.mmc/write_guard` shows its state, how many writes passed,
  the lowest and highest sector written, and how many commands were refused.
- The bootloader isn't ours and isn't held back: after a crash it may write a dump to `expdb`, see
  [Getting into each mode](#getting-into-each-mode).

## Alpine
A normal small Linux with many packages, in the folder `/data/alpine` on `userdata`. Version 3.25.1, from 2026-12-15.
It was the newest stable one, and its branch gets fixes until 2028-11-01.

| | |
|---|---|
| Put it there, from the laptop | `tools/venv/bin/python scripts/install_alpine.py` |
| The same without the laptop, over Wi-Fi | `alpine install`, then `alpine start` |
| Go inside | `alpine`, or log in over the cable, which leads there. `exit` comes back |
| Programs | `apk update`, `apk search WORD`, `apk add NAME`, `apk del NAME`, all inside |
| How it is | `alpine status`, and `startup` for what the start left out |
| Stop and start it | `alpine stop`, `alpine start` |
| Begin again | `scripts/install_alpine.py --again`. **Deletes all that was installed in it.** `/root` stays |

- **It runs beside our own system, not in place of it.** Our system stays in RAM and stays in charge: screen, buttons, sleep,
  charging, watchdog, storage, Wi-Fi. Alpine is entered with `chroot`. Reasons:
  - Nothing that happens to Alpine can take away the shell over USB or a clean switching off. Had it replaced our
    system, a broken Alpine would be a phone without a shell.
  - Stopping it is simple: its processes are one control group.
  - The price is two small systems: our RAM disk, about 7 MB, stays in memory.
- **Shared:** kernel, devices, network, name servers and `/root`. **Its own:** programs, settings, users, `/tmp` and `/run`, both in RAM.
- **Our commands work inside too:** `wifi`, `screen`, `sound`, `torch`, `sensors`, `storage`, `suspend`, `startup`, `reboot`, `poweroff`.
  `phone` opens a shell of our own system.
- **Nothing starts in it by itself.** `/etc/maphone/start` inside runs once at each start, and is yours to change. As it is, it starts
  OpenRC's services if `openrc` is installed: `apk add openrc`, then `rc-update add NAME`. A service of maphOS can take
  its place.
- **The serial shell is always our own system's**, and it doesn't read `/root/.profile`, so nothing in a file can take it away. If the
  login over the cable hangs, because of a bad `/root/.profile` or whatever else in Alpine, try Ctrl+C, and else use the serial shell.
- **Leave it out without a laptop:** the phone buzzes shortly about 2 seconds after our system starts. Hold Volume Down **after** that, for a second. Not earlier:
  the preloader has a mode of its own for pressed keys (its text says "download keys are pressed"). Three
  short buzzes confirm it.
- **Limits:** everything in it may use all memory but 128 MB together, and 8192 processes. So a program that eats all memory ends, and
  the shell over USB stays. `/sys/fs/cgroup` inside is its own group, for groups below it.

### Security
- **`chroot` is no wall.** Root in Alpine is root on the phone and can walk out. Landlock, seccomp, control groups and namespaces are
  there for maphOS to build a sandbox with.
- **Namespaces only for root.** `/proc/sys/user/max_user_namespaces` is 0, as making them without root had many holes in the past.
  A browser's sandbox may need them: write 1000 there then.
- **No way in over Wi-Fi.** Only the login listens, on the cable, and `/init`'s rule for its address is unchanged. A server that you start in
  Alpine **is** open to the Wi-Fi, unless it listens on `127.0.0.1` only. That includes every service of `rc-update`.
- **Where it comes from:** the file's hash is in `rootfs/lib/alpine/release`, and checked on the laptop and on the phone. It was written there after
  checking the signature of Alpine's release key. Packages: `apk` checks the signature of each list and package.

### Without power in the middle
- **Installing Alpine:** it gets its name only when it is complete. What is left of a try goes away at the next one.
- **Installing packages:** `apk` can leave a package half there. `apk fix` repairs it.

### After a crash
The phone restarts by itself, and looks how far the last start had got. What crashed it isn't tried twice in a row. So
if the storage or Alpine is the cause, it doesn't restart for ever. The rules are in [startup's README](../rootfs/lib/startup/README.md).

- Left out is what was just starting. If it crashes again without Alpine, the storage is left out too. A crash later costs
  nothing, unless it happens three times in a row within 5 minutes of a start. So: four crashes in a row at most, then a shell.
- The same if a start hangs and you restart the phone: it is tried once more, and then left out. And after five starts in a row that
  ended within 5 minutes for any reason, both are left out once.
- It says so at login, in `startup`, `storage` and `dmesg`, and with three short buzzes.
- The next start is normal again. `startup start` brings everything back at once.
- This can't help if something else is the cause, or if the kernel crashes before `/init` runs. Then it does restart for ever.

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
