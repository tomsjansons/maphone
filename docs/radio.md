# The radio block: Wi-Fi, Bluetooth, GPS, FM

`CONSYS_6580` is a part of the main chip with a processor of its own. All four radios
share it. Wi-Fi has a driver now, which was **never tried on the phone**. The other three have none.

| Step | State |
|---|---|
| Switch the block on, read its ID | Works: `0x6580` |
| Talk to its processor, load both patches, restart it | Works: every answer is byte for byte what the stock driver expects |
| Read from its fuses which voltage the transmitter needs | Works: 3.5 V |
| Set 3.5 V, calibrate the radio | Written, not tried |
| Load the Wi-Fi firmware, scan, connect, send and receive | Written, not tried |
| The command `wifi`: scan, join with WPA2 or WPA3, reconnect, address and names | Works in the emulator, with Linux's simulated Wi-Fi cards |

## The voltage
`VCN33` feeds the transmitters of Wi-Fi and Bluetooth, through the two switches
`vcn33-wifi` and `vcn33-bt`. It can give 3.3, 3.4, 3.5 or 3.6 V, in bits 3:2 of the power
chip's register `0x416`. It starts with 3.6 V.

A fuse in the radio block says what this chip needs. On this phone it reads 2, in 51 of 51
tries. The stock driver (`wmt_set_pmic_voltage` in `wmt_drv.ko`) turns that into 3.5 V, each time
before it calibrates the radio. So Android never uses the radio at 3.6 V here.

**Approved by the user on 2027-01-01:** 3.5 V on this supply, and no other value. Our regulator
driver can't set another one. The radio driver reads the fuse, sets the voltage, reads the register back
and only then goes on. It is one field of one register, from 3 to 2, and 0.1 V **lower**. Nothing else
hangs on `VCN33` in the stock device tree. Written, not tried on the phone yet.

Until then the supply is on at 3.6 V in its low power mode, for about 0.6 seconds. Stock
does the same, from its start until the first time it reads the fuse.

## What we have
- `drivers/soc/mediatek/mt6580-consys.c`: switches the block on and off, and talks to its
  processor. Drivers of the radios call `mt6580_consys_get()` and `put()`. The first one in
  switches it on, the last one out switches it off.
- `drivers/net/wireless/mediatek/mt6580/`, the Wi-Fi driver: `hif.c` has the registers and loads the
  firmware, `mac.c` scans, joins and moves frames.
- `kernel/parts/radio.dtsi`, and the part `radio` in the build command.
- `scripts/build_wpa.sh`: builds `wpa_supplicant`, which does the login. `rootfs/bin/wifi` is the command
  that uses it. See [using Wi-Fi](#using-wi-fi).
- `scripts/extract_wifi.py`: gets the firmware and this phone's calibration from the backup.
  It refuses a calibration with a wrong checksum, version or range. This phone's passes.

```sh
python3 -I scripts/extract_wifi.py backup/a30/full build/wifi-firmware
python3 scripts/build_image.py
```

After that the RAM disk has both, 684 KB more in the image and 921 KB of memory. **Such an image holds the phone's MAC address. Don't
share it.** To leave it out again, delete `build/wifi-firmware`.

### Switching on
The order is that of the stock driver: `VCN33` and `VCN18`, 26 MHz from the phone's crystal,
memory, processor in reset, power domain, ID, processor out of reset. Off is the reverse.

Three things that are easy to miss:
- **Memory protection.** The bootloader bars the radio block from all memory, with area 7 of the
  memory controller. The driver opens its 2 MB with area 6. Stock does the
  same for 512 KB of them.
- **The power domain is in a node of its own** in the device tree. In the block's own node Linux
  would switch it on before the driver runs, so before the supplies. A device made for that node
  would keep the graphics chip's domain on for good, as Linux then waits for its driver.
- **Patch 1_1 goes first**, to `0xf00a0000`, then 1_0, to `0x60000`. The numbers are in
  the last four bytes of each file's header.

Measured with 50 rounds of on and off: 0.64 to 0.68 s each, always the same answers, nothing else
in `dmesg`. Afterwards the registers show supplies, clock and power domain off. The current
wasn't measured.

## Using Wi-Fi
```sh
wifi scan     # the networks around
wifi join     # asks for name and password
wifi status
wifi off      # forgets the login, and the radio has no power
```

- **Off until used.** The radio has no power until the first `scan` or `join`.
- **It connects again by itself** when the network comes back, the phone slept, or the firmware crashed.
  While the network is away it looks for it less and less often, at the end every 2 minutes.
- **The login** is in `/tmp/wifi/config`, so only in memory, readable by root only. A program can pipe it in:
  `join` reads two lines, name and password. They are never on a command line or in a log.
  `scripts/join_wifi.py` does that from the laptop, over the cable.
- **Nobody in the Wi-Fi reaches the phone.** Nothing listens there. Linux would answer for the cable's address
  on Wi-Fi too, so a rule in `/init` drops such packets. Without it, a file sent with `push_to_phone.py` could
  have been replaced from the Wi-Fi. The root shell also checks by itself that packets come from `usb0`.

`scripts/test_wifi_emulator.sh` checks all of that between two simulated cards, also with an attacker in the
same Wi-Fi who knows all addresses. It can't test the driver.

## Why mac80211
Linux has two ways to write a Wi-Fi driver: `cfg80211` for firmware that joins networks by itself,
`mac80211` for firmware that leaves it to Linux. This one is the second kind. Its commands have no "join":
the stock driver writes the login and association frames itself, asks the firmware to stay on a channel
meanwhile, and then tells it about the access point. What the firmware does alone: scanning, encryption, speeds,
joining frames together, and sleeping between beacons.

It takes and gives data as Ethernet frames, where `mac80211` wants them as in the air. The driver converts.
`mt76` can't be used: its SDIO chips have the same registers, but newer packets and commands.

### Checking the login on the phone
The laptop's Wi-Fi and the phone are in the same network then. From the laptop, and only against the
phone's own address there:

1. `nc -l -p 99` on the phone, and connect to it from the laptop. This must work, or the rest proves nothing.
   Many routers keep Wi-Fi devices apart.
2. All TCP ports of the phone's Wi-Fi address: none open. Port 23 over the cable: open.
3. With the cable's network switched off on the laptop, send to `10.213.77.1` through the Wi-Fi with the phone's MAC
   address set by hand: no answer on port 23. Needs `sudo` on the laptop, so the user decides.

## What is left
1. **Try it on the phone**, step by step: 3.5 V and calibration, firmware, scan, join, traffic.
2. **Measure**: current with Wi-Fi off, idle and connected; speed; an hour of scans; 50 times off and on.
3. To find out there, because the source doesn't say: whether frames come marked as encrypted, whether the firmware
   removes what encryption added to protected management frames, and whether beacons still arrive while connected.
4. **Keep the login** over a restart, once the phone has storage that we may write.
5. Bluetooth, GPS and FM.

For transmitting: power only from this phone's calibration and the stock limits, channels 1 to 13,
at most 20 dBm. The driver has both limits built in and doesn't start without calibration.

## The Wi-Fi interface
From the vendor's source and `wlan_drv.ko`. **None of this has been tried.** Numbers are
little endian.

**Registers** at `0x180f0000`, interrupt SPI 155:

| | |
|---|---|
| `0x00` WCIR | Chip ID. Bit 21: firmware runs |
| `0x04` WHLPCR | Bit 0/1: interrupts on/off. Bit 8: write to let the chip sleep, reads 1 while it is ours. Bit 9: write to wake it, then wait for bit 8 |
| `0x0c` WHCR | Bit 1 clear: reading WHISR clears it |
| `0x10` WHISR, `0x14` WHIER | 0: sent, 1: received on port 0, 2: on port 1, 3: fault, 31: firmware crashed |
| `0x20`, `0x24` WTSR | Buffers that got free, a byte per queue |
| `0x28`, `0x2c` WTDR | Send, port 0 and 1 |
| `0x30`, `0x34` WRDR | Receive, port 0 and 1 |
| `0x50` WRPLR | Length waiting on port 0 (low half) and 1 (high half) |
| `0x58` HSTCR | Write before each transfer: `1 << 24 \| port << 20 \| length`. Ports: 0, 1 send; 2, 3 receive. Length in multiples of 4 |

Receiving gives 4 more bytes than the length says. Sending needs nothing extra.

**Loading:** file `wifi.bin` starts with "MTKW", a CRC32 and a list of sections with offset, length and
address. Each goes out in pieces of up to 2048 bytes behind `{len16, 0, 0, 1, seq, 0, 0}` and
`{address, length, crc32, mode}`, with an answer to each. Mode is `0x80000001`: answer, encrypted. Then command 2 with `{1, 0x6a000}` starts it.
Wait for bit 21.

**Packets** have a 16 byte header when sent and 12 when received, and carry Ethernet frames, not
802.11. Queue 4, on port 1, is for commands, management frames and logins (802.1X). After the start the
queues have room for 1, 36, 1, 1, 4 and 1 packets: background, normal, video, voice, commands, broadcast.

**Commands:** `{len16, 0, 0x50, id, set, seq, 0}` and a body. Events: `{len16, type16, id, seq, 0, 0}`.

**Calibration:** `calibration.bin`, in the order the stock driver sends it. Offsets are in the file.

| Command | From |
|---|---|
| `0x28` transmit power | 40 bytes at 12, as byte 196 is 1 |
| `0x31` radio settings | 144 bytes at 52 |
| `0x13` allowed channels | Ours: 2.4 GHz, 1 to 13 |
| `0x4a` limits per country | Stock's default, no entries |
| `0x36` limits on channels 1 and 11 | Bytes 199 to 201, as byte 198 is 1 |

The MAC address is at 4. Command `0xc9` has more power offsets, 200 bytes at 268. It is only sent if byte
468 is set, which it isn't on this phone. The last byte of `0x36` says whether channels 12 and 13 are allowed.

## Other facts
- **Serial port to the processor** (`BTIF`, `0x1100e000`): gate 12 in the same register as the other
  slow devices. 16 bytes out, 8 in. The driver works without DMA.
- **STP**, on top of it: header `{0x80 | seq << 3 | ack, type << 4 | len >> 8, len, sum}`, data,
  CRC-16. Types: 0 Bluetooth, 1 FM, 2 GPS, 3 Wi-Fi, 4 commands for the block, 5 crash, 6 log. Until the
  driver asks for reliable mode, there are no sums and no acknowledgements.
- **Bluetooth, FM and GPS** use that port for everything. Each adds its type in `stp_received()`.
- **Sleep** of the block's processor is left out. Worth a look if Wi-Fi draws much while idle.
