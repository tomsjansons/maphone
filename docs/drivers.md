# Driver work: queue, rules and routine

Goal: every device in the phone works on our kernel. One item at a time: one thread
writes and tests it on the phone, another model reviews it, the findings are fixed, and
it is merged into `main` and pushed. Then the next item.

**What it is for**, in the user's words: a mini Linux box. It starts our system by itself, runs
without the cable, and keeps files. So standing alone (power, Wi-Fi, storage, input on
the phone itself) matters more than the cameras and the modem.

## Queue
States: `next`, `working`, `done`, `hold` (waits for the user, see the last section).

| # | Item | State |
|---|---|---|
| 1 | Processor temperature, and stopping before it overheats | done |
| 2 | Clock that survives a restart (RTC in the power chip) | done |
| 3 | USB networking to the laptop | done |
| 4 | Accelerometer (STK8BAxx or QMA981) and light/proximity (STK3x1x) | done |
| 5 | All 2 GB of memory | done |
| 6 | Touch through its interrupt instead of polling | done, finger test waits for the user |
| 7 | Flashlight | done |
| 8 | SD card slot | done, needs a card to test |
| 9 | Processor speed control and idle | done up to 1001 MHz |
| 10 | Real screen driver: off, on, sleep | done |
| 11 | Graphics chip (Mali-400, `lima`) | done |
| 12 | Sound: speaker, microphone, headset | done, headset needs one to test |
| 13 | Wi-Fi, then Bluetooth, GPS and FM radio | working: Wi-Fi first. 3.5 V is approved. See [radio.md](radio.md) |
| 14 | USB host, for plugging in devices | hold: needs an adapter, a USB device and hands |
| 15 | Suspend | done: suspend to idle. Power button and real cable wait for the user |
| 16 | Cameras | |
| 17 | Mobile modem | |
| 18 | Writing to internal storage, `userdata` only | working. Approved |
| 19 | Vibrator strength | working, together with 13. Android's voltage is approved |
| 20 | Hardware restart at 117 °C, through the thermal controller and watchdog | done |
| 21 | A terminal and keyboard on the screen | after 15, 18 and 13 |
| 22 | A full Linux (packages, users) on `userdata`, started from our RAM disk | after 18 |
| 23 | No way back into Android by accident: our system in `boot` too | after 22 |

## Rules
On top of those in `CLAUDE.md`:

- From the laptop, write only `recovery`, through `scripts/try_kernel.py`. In the kernel, eMMC
  stays read only except for `userdata`, which the user approved on 2027-01-01, with the loss
  of all that is on it.
- The user also gave up Android itself, as the backup has it. That is no reason to write to
  `system`, `vendor` or `boot` before an item needs it. The partitions named in `CLAUDE.md` stay
  forbidden.
- Never change a regulator's voltage. Switching on a supply at the voltage the bootloader
  left is fine if the stock kernel does the same. If an item can't work without changing a
  voltage, stop and report. Approved by the user on 2027-01-01, and nothing beyond them:
  - `VCN33` from 3.6 to 3.5 V, as the fuse asks.
  - `VIBR` from 1.2 V to exactly what stock Android uses.
- Don't transmit on mobile bands, and don't guess radio calibration values.
- Keep serial numbers, IMEIs and MAC addresses out of the repository, logs and reports.
- Vendor firmware is not ours to publish. Extract it with a script into `build/`.
- Say what was measured and what is a guess. "It compiles" is not "it works".

## Set up a fresh checkout
A new worktree has no `build/`, `backup/` or `tools/venv`. The user's main checkout has
them. Treat that checkout as read only.

```sh
M=/home/toms/dev/maphone
scripts/setup_kernel.sh
mkdir -p backup/a30/critical && cp $M/backup/a30/critical/recovery.bin backup/a30/critical/
```

Then follow [build.md](build.md) from step 2. Use `$M/tools/venv/bin/python` wherever the
docs say `tools/venv/bin/python`.

## Where to look things up
All under `/home/toms/dev/maphone/build`, on this laptop only:

| | |
|---|---|
| `k/ref-3.18.79` | Vendor kernel for the same chip. Best source for registers. Built for another board |
| `stock/a30.dts` | This phone's own device tree, decompiled |
| `../backup/a30/full/odmdtbo.bin` | The rest of the device tree: sensors, touch, cameras, pins. The bootloader adds it to `a30.dts`. Skip 1024 bytes, then `dtc -I dtb -O dts` |
| `stock/vmlinux.raw` | This phone's stock kernel, load address `0xc0008000`, ARM code (not Thumb) |
| `stock/vendor-init` | Vendor start-up scripts |
| `lk/` | Bootloader disassembly helpers, load address `0x81e00000` |
| `k/out-*/HANDOFF.md` | Notes from the first drivers, with their guesses |
| `../backup/a30/full` | Partition dumps, private. `vendor.bin` and `system.bin` are ext4; read with `debugfs` |

Board facts come from the stock device tree and kernel, not from the reference source.

## Write
- Work in `build/linux` and commit there, in small commits with author
  `maphone <maphone@localhost>`. Write the patches out as in
  [build.md](build.md#changing-things). `scripts/setup_kernel.sh` must then say "Ready".
- Extend a mainline driver if one fits. Write a new one only if none does.
- Only what this phone needs, built in, no modules. Warning-free with `W=1`.
- A device gets its own file in `kernel/parts` unless it belongs in an existing one. Options
  go in `kernel/phone.config`. Add new parts to the command in `build.md`.

## Test
The phone is on USB and only one thread uses it at a time.

1. `scripts/build_kernel.sh emulator` and `scripts/test_kernel_emulator.sh` still pass.
2. Build **without** `FINAL=1`, and run `scripts/try_kernel.py` on it. Such an image
   restarts by itself if the laptop can't reach it. Don't flash an image with `FINAL=1`
   before the same code came up as a test build.
3. Test the device with `scripts/run_on_phone.py`, and check that the rest still works:
   four cores, touch, buttons and charging drivers loaded, no new errors in `dmesg`.
4. Finish by flashing the `FINAL=1` image, so the phone is left in a good state.

A test build that restarts for any reason comes back without `/tmp/keep`. Create it again
within a minute, or the watchdog restarts the phone, again and again, until you do.

Images built before the clock was added can go to Android after a watchdog restart, and
Android puts the stock `recovery` back. See [device.md](device.md#getting-into-each-mode) for the
way out.

If `try_kernel.py` says LOST, wait a few minutes and look for the phone on USB again. If
it stays away, stop and report: it may need the user to hold Power. Don't drain the
battery: below 3.5 V fastboot refuses to flash.

The webcam (`GC21 Video`, usually `/dev/video2`) shows the phone's screen:

```sh
ffmpeg -loglevel error -y -f v4l2 -i /dev/video2 -vf "select=gte(n\,15)" -frames:v 1 OUT.jpg
```

Keep the pictures out of the repository: they show the user's room.

## Hand over
Commit to the thread's branch, but don't merge or push: the orchestrator does that after
the review. Update `docs/new-kernel.md` (state), `docs/log.md` (what was done) and, for
new facts about the phone, `docs/device.md`. Report in 20 lines at most: what works, with
the measured evidence; what is a guess; what needs the user.

## Waiting for the user
Steps that need hands on the phone. Nothing else waits for these.

- **Power off:** unplug USB, run `poweroff`, and see that the phone stays off.
- **Internet through the laptop:** try the commands in
  [device.md](device.md#network-over-usb). They need sudo.
- **Movement, light and proximity:** open a shell on the phone
  (`nc -t 10.213.77.1 23`) and run `sensors`. It shows a new line five times a second;
  Ctrl+C stops it.
  - Hold the phone upright, then on its left edge, then upside down, then flat with the
    screen up and with it down. The words must match, with about 9.8 on that axis.
  - Shine a lamp on the top of the screen: the light value must rise a lot.
  - Put a finger on the glass next to the earpiece: "far" must become "NEAR". Note the
    highest number, and the distance at which it changes.
- **Touch through its interrupt:** open a shell on the phone as above, with the drawing
  program on the screen as usual.
  - Run `grep gsl968 /proc/interrupts` twice without touching: the number must not change.
  - Tap once and run it again: about 5 to 15 more. Hold a finger still for 10 seconds: about
    600 more.
  - Tap all over the screen, drag slowly and fast, draw with two fingers and lift them one
    after the other, and drag off each edge of the screen. No line may go on after
    the finger is gone, and the next tap must start a new one.
  - Hold a finger still for 10 seconds: note if the mark is interrupted. A simulated finger
    was lost for 0.2 seconds after 2 seconds, with polling too.
  - If touch is worse than before, delete the `interrupts-extended` line in
    `kernel/parts/touch.dtsi` and build again: then it polls as before.
- **Torch:** open a shell on the phone as above and look at its back.
  - Run `torch 1`, then Ctrl+C; the same with 2 and 3. Each must be brighter than the one
    before, and steady.
  - Leave `torch 3` on for 5 minutes with a finger near the LED now and then. Warm is fine;
    if it gets too hot to touch, stop and lower `max-brightness` in `kernel/parts/torch.dtsi`.
- **SD card:** needs a card whose contents don't matter. Writing and reading a card was never
  tried. On the laptop, for step 1 and 2:

  ```sh
  zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -static -Os -s -o build/readpin src/readpin.c
  tools/venv/bin/python scripts/push_to_phone.py build/readpin /tmp/readpin
  ```

  Then open a shell on the phone as above. If a card only fits in with the phone off, put it
  in first, and skip the steps without a card.
  1. Without a card, run `chmod +x /tmp/readpin; /tmp/readpin 3`. It should say 1.
  2. Put the card in and run it again. **0 means that the detect switch is connected**; then
     `kernel/parts/sdcard.dtsi` can use it. 1 means that it isn't, and nothing is wrong.
  3. Run `dmesg | tail`. Within 2 seconds there must be a line with `mmcblk1` and the card's
     size. If the card was in when the phone started, check its name first with
     `ls /sys/class/mmc_host/mmc1/mmc1:*/block`. `ls /dev/mmcblk1*` shows its partitions.
  4. Write a file: `mkdir -p /mnt; mount /dev/mmcblk1p1 /mnt`, then
     `dd if=/dev/urandom of=/tmp/a bs=1M count=100` and `time sh -c 'cp /tmp/a /mnt/a; sync'`.
     If there is no `mmcblk1p1`, use `mmcblk1`.
  5. Read it back: `umount /mnt; mount /dev/mmcblk1p1 /mnt; time sha1sum /tmp/a /mnt/a`. Both
     sums must be equal. Expect 10 to 20 MB/s. Repeat this step twice.
  6. Run `umount /mnt`, take the card out and run `ls /dev/mmcblk1*`: nothing may be left after
     2 seconds. Put it in again: step 3 and 5 must work as before.
  7. Run `dmesg | grep mmc1`. If there are errors with `-84`, set `max-frequency` in
     `kernel/parts/sdcard.dtsi` to 25000000 and build again.
- **Faster processor, a decision:** 1300 MHz instead of 1001 needs 1.31 V instead of 1.15 V on a
  supply that the whole chip shares. Android does that. It means more heat and a good deal of
  work, see [device.md](device.md#more-than-1001-mhz). Not recommended for now.
- **Power button and screen:** press Power briefly, then for about a second, a few times each:
  every press must switch the screen off or on once. With the screen off, the volume buttons
  must not wake it. Look for flicker when it comes on, which the webcam can't show.
- **Sleep:** never tried with a finger or without the cable. Do it while you can hold Power for a restart.
  1. Open a shell as above and run `setsid sh -c 'sleep 20; suspend 120' &`, then pull the cable out within 20 seconds.
     The screen goes dark.
  2. After half a minute press Power briefly: the screen must come on within a second. If it doesn't, it
     wakes by itself after 2 minutes, with the screen off. Pulling or plugging in the cable wakes it too.
  3. Repeat it, but plug the cable in instead of pressing Power. The shell must come back within a few
     seconds. The volume buttons and touching the screen must not wake it.
  4. If all that works, switch on sleeping by itself: change the 0 in `rootfs/etc/autosleep` to 60 and
     build again, or try it first with `echo 60 >/etc/autosleep`. Then the screen off for a minute without
     a cable means asleep.
  5. Leave it asleep overnight without the cable, and compare
     `cat /sys/class/power_supply/battery/voltage_now` before and after. That is the real test of
     [how long the battery lasts](device.md#current-while-asleep).
- **USB cable:** with our system running, pull the cable out, wait 10 seconds and put it back.
  The shell and the network must come back within a few seconds. If not, hold Power until the
  phone restarts.
- **Graphics:** run `scripts/gpu_test.sh` and then the cube from [gpu.md](gpu.md), to see it move.
- **Sound with a headset:** needs one with a microphone and a button. Open a shell on the phone
  as above. Everything here starts quiet; **put the headset on only after step 2**.
  1. Run `sound tone 1000 2 -20`: the loudspeaker must play. Plug the headset in and run `sound`
     after 2 seconds: "Headphone Jack" and "Headset Mic Jack" must be on, "Speaker Switch" off.
  2. Run the tone again, with the headset at arm's length: it must come from there, and the
     loudspeaker must be silent. Then put it on, and try `left` and `right` at the end:
     `sound tone 1000 2 -20 left`.
  3. Run `sound set "Capture Source" "Headset Mic"`, then `sound record /tmp/a.wav 4` and speak.
     `sound play /tmp/a.wav` must sound like you. Afterwards set "Main Mic" again.
  4. Run `hexdump /dev/input/event2` and press the button: each press and each release must
     show new lines at once. Ctrl+C ends it. (If nothing comes, check with
     `cat /sys/class/input/event2/device/name` that this is the headset.)
  5. Pull the headset out while a long tone plays: the loudspeaker must take over within a second.
  6. The same with plain headphones, without a microphone: "Headphone Jack" must be on within a
     second and "Headset Mic Jack" off.
- **Sound by ear:** play some music with `sound play`, on the loudspeaker and the earpiece, at the
  starting volume and up to `sound set "Master Playback Volume" -5dB`. Listen for crackling
  and for clicks at the start and end. See [sound.md](sound.md).
- **USB host:** needs a USB-C or micro USB OTG adapter and something to plug in, such as a keyboard
  or a stick. The phone has one port, which is also our way in, so nobody can test this alone.
