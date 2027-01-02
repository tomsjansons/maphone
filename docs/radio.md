# The radio block: Wi-Fi, Bluetooth, GPS, FM

`CONSYS_6580` is a part of the main chip with a processor of its own. All four radios
share it. **Wi-Fi works.** The other three have no driver yet.

| Step | State |
|---|---|
| Switch the block on, read its ID | Works: `0x6580` |
| Talk to its processor, load both patches, restart it | Works: every answer is byte for byte what the stock driver expects |
| Read from its fuses which voltage the transmitter needs | Works: 3.5 V |
| Set 3.5 V, calibrate the radio | Works |
| Load the Wi-Fi firmware, scan, connect, send and receive | Works, see [what was measured](#what-was-measured) |
| The command `wifi`: scan, join with WPA2 or WPA3, reconnect, address and names | Works with WPA2. WPA3 only in the emulator so far, with Linux's simulated Wi-Fi cards |

## The voltage
`VCN33` feeds the transmitters of Wi-Fi and Bluetooth, through the two switches
`vcn33-wifi` and `vcn33-bt`. It can give 3.3, 3.4, 3.5 or 3.6 V, in bits 3:2 of the power
chip's register `0x416`. It starts with 3.6 V.

A fuse in the radio block says what this chip needs. On this phone it reads 2, in 51 of 51
tries. The stock driver (`wmt_set_pmic_voltage` in `wmt_drv.ko`) turns that into 3.5 V, each time
before it calibrates the radio. So Android never uses the radio at 3.6 V here.

**Approved by the user on 2027-01-01:** 3.5 V on this supply, and no other value. Our regulator
driver can't set another one. The radio driver reads the fuse, refuses any value but 2, sets the voltage, reads the
register back and only then goes on. It is one field of one register, from 3 to 2, and 0.1 V **lower**. Nothing else
hangs on `VCN33` in the stock device tree. Measured: the register goes from `0x1c` to `0x18`, and nothing else in it
changes.

**The calibration after it:** the radio measures itself, command `01 14 01 00 01`. We expected the 6 bytes of the stock
source. This phone sends 630: the same type, a length that is right, status 0, the expected 1, and then a block of
results. Stock takes only the first 6 bytes, and `wmt_core_init_script` in the phone's `wmt_drv.ko` compares every
answer except this kind: "do not care this EVT", says the source. Our driver receives all of it, keeps the first
32 bytes and the length, checks type, length, status and the 1, and ignores the results. They belong to this phone, so they are nowhere in the repository or the log.

Until then the supply is on at 3.6 V in its low power mode, for about 0.6 seconds. Stock
does the same, from its start until the first time it reads the fuse.

## What we have
- `drivers/soc/mediatek/mt6580-consys.c`: switches the block on and off, and talks to its
  processor. Drivers of the radios call `mt6580_consys_get()` and `put()`. The first one in
  switches it on, the last one out switches it off.
- `drivers/net/wireless/mediatek/mt6580/`, the Wi-Fi driver: `hif.c` has the registers and loads the
  firmware, `mac.c` scans, joins and moves frames.
- `kernel/parts/radio.dtsi`, and the part `radio` in the build command.
- `scripts/build_wpa.sh`: builds `wpa_supplicant`, which does the login, with `src/one_heap.c`, which keeps it from growing. `rootfs/bin/wifi` is the command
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
wifi join     # asks for name and password. "wifi join hidden" if the scan shows it without a name
wifi status
wifi off      # forgets the login, and the radio has no power
```

- **Off until used.** The radio has no power until the first `scan` or `join`.
- **It connects again by itself** when the network comes back, the phone slept, or the firmware crashed.
  While the network is away it looks for it less and less often, at the end every 2 minutes.
- **Sleep:** the radio goes off before the phone sleeps and starts when it wakes, in the background, so the screen
  doesn't wait for it. It looks for the network at once. Nothing reaches the phone by Wi-Fi while it sleeps.
- **With the screen off, traffic keeps the phone awake:** one packet or more sent per second over connections, which a download does
  too. It sleeps once that was over for the time in `/etc/autosleep`. Pings from others in the Wi-Fi don't count.
  A connection that is open but quiet doesn't either. See [autosleep](../rootfs/lib/autosleep/README.md).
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
For when the phone is in the laptop's Wi-Fi. Only the phone is asked, and no setting of the laptop changes.

```sh
# on the phone, over the cable
wifi status                          # shows its address
nc -lk -p 9999 -e /bin/true &        # shows that packets of the test arrive
netstat -ltun                        # open: 10.213.77.1:23, this 9999, and UDP 67. Nothing else
# on the laptop
sudo python3 -I scripts/check_wifi_closed.py ADDRESS
# on the phone
kill $!
```

It should print twelve lines: eleven with `ok`, then `OK: nothing but the test's own server can be reached`.

- **UDP 67** hands out the laptop's address on the cable. It shows as `0.0.0.0`, but only listens on `usb0`: a packet to
  it over Wi-Fi is refused (tried).
- **First three lines:** the test's own server answers on the phone's Wi-Fi address, the login answers over the cable,
  and packets made by hand arrive. If one of these is `BAD`, the rest proves nothing. Many routers keep Wi-Fi devices apart.
- **The fourth:** the same packet with the laptop's cable address as sender. The phone drops it, as that
  address doesn't belong in the Wi-Fi (`rp_filter`), so `no answer`.
- **Next four:** login and server at `10.213.77.1`, asked through the Wi-Fi, with the laptop's own
  address and with its cable address as sender. All must say `no answer`.
- **UDP 67:** `refused`. That server is for the cable only, see above. If it were reachable, it would be `silent` or `answers`.
- **Last two:** of all 65535 ports on the Wi-Fi address only 9999 is open, and every port answered. Silent ports
  can also come from a bad connection, so then run it again.

**Passed on the phone on 2027-01-02:** ten lines, in 26 seconds. Only 9999 was open, and no port was silent. The line for
UDP 67 came later and was tried by itself. That image had an older RAM disk than the finished one: `wifi` didn't yet
keep the small files of `wpa_cli` in its own folder, and `autosleep` didn't know zeros in front of a count. Nothing
about addresses, routes, the packet rule or the login differed. Run it again after
changes to addresses, routes, the packet rule or the login.

## What was measured
On 2027-01-02, on the phone, in a home network with WPA2 on channel 11, about -50 dBm. The cable was in.

| | |
|---|---|
| Switching on, with calibration and firmware | 3.3 s |
| `wifi join`, until there is an address | 5.4 s |
| Connected again after off and on | 4.6 to 5.1 s, 50 of 50 |
| Connected again after waking | 4.6 to 4.7 s, 5 of 5 |
| Connected again after the firmware crashed | 7 s. After several crashes it waits longer each time: 1, 2, 4 s and so on, up to 4 minutes. 10 minutes without one end that |
| Download of 10 MB | 31 to 39 Mbit/s. Three had the right checksum |
| Ping to the router | 4.5 ms, none of 20 lost |
| An hour of scans, one every 4 seconds, while connected | 861 scans with 6 or 7 networks each, never none. No ping lost, 43 downloads of 10 MB worked. 42 °C |
| Packets sent while connected and idle | None in 40 s, so the phone can go to sleep |

**Current**, compared with Wi-Fi off, measured as in [Power](device.md#power):

| | |
|---|---|
| On, not connected | 1.1 ± 0.8 mA |
| Connected and idle | 5.5 ± 0.3 mA |
| The first 10 seconds after connecting | About 18 mA, until the firmware sleeps between beacons |
| Downloading | About 90 mA |

- **Crashes** were provoked with the stock kernel's own test command (`01 02 01 00 08`), in a test build only. Its two
  others, `09` and `0a`, don't disturb Wi-Fi.
- **Beacons** reach Linux for about 4 seconds after connecting, then the firmware keeps them. It is told the
  rhythm and mode 2, "wakes up fast".
- **Memory:** `wpa_supplicant` takes 1.1 MB and stays there. In the hour it still grew to 7.6 MB, see `src/one_heap.c`.
- **No "disabling" lines** for `vcn18`, `vcn28` or `vcn33` after the start.
- **Found on the phone:** mac80211 refuses a driver without `set_rts_threshold`, even if the firmware picks the
  speeds, and cfg80211 refuses a list of combinations that allows one interface only. Binding the driver a second time
  crashed the kernel, as cfg80211 writes into the table of speeds and ours was constant. All three are fixed.
- The temperature stayed below 46 °C.

## What is left
1. Find out, because the source doesn't say:
   - **Protected management frames, received.** Does the firmware decrypt them, and drop old ones sent again? Until that is
     known, the driver doesn't claim so, and Linux decrypts and checks them itself. If the firmware did it already, Linux
     drops them: then a goodbye from the access point goes unnoticed until its beacons stop.
   - **The same, sent.** The driver hands them over unencrypted but marked as protected. The vendor's source says that the
     hardware sees the mark and encrypts. If it doesn't, Linux has to (`IEEE80211_KEY_FLAG_SW_MGMT_TX`).
   - To test both, and WPA3: an access point that requires protection, leave with `wifi off`, and let it send the phone away.
   - **Data frames sent again by an attacker.** Linux can't notice them, as the packet numbers are gone when a frame arrives.
     The driver says that the chip checks them, which is a guess. To test, a second Wi-Fi card has to record a frame and send it again.
2. A download with the screen off and no cable: it must not be cut. Needs somebody to pull the cable.
3. **Keep the login** over a restart. There is storage for it now, but whether it may be written there is for the user to decide.
4. Bluetooth, GPS and FM.

For transmitting: power only from this phone's calibration and the stock limits, channels 1 to 13,
at most 20 dBm. The driver has both limits built in and doesn't start without calibration.

## The Wi-Fi interface
Numbers are little endian. Used on the phone: everything that scanning, joining with WPA2 and moving data needs.

**Where it comes from:**
- **Source:** the driver "gen2" in <https://github.com/docs007/MT6580-Kernel-3.18>, commit `ad5fad49665d` of
  2017-09-19, in `drivers/misc/mediatek/connectivity/wlan/gen2`. It is for the same chip, but another phone.
  The kernel source in `ref-3.18.79` doesn't have it.
- **Module:** this phone's own `wlan_drv.ko`, from the `vendor` partition in the backup, by disassembly.

| Layout | Known from |
|---|---|
| Registers, loading the firmware | Source and module |
| **Transmit power `0x28`, radio settings `0x31`, channels `0x13`, limits `0x4a` and `0x36`, `0x3d`** | **Module, each field**, same as the source |
| **Scan `0x04`, channel for the login `0x20`, radio part of the access point `0x1d`** | **Module, each field**, same as the source |
| Access point `0x16`, and the header of sent packets | Source. Offsets in the module match |
| Access point's station, its priorities, keys, multicast, sleeping, aggregation window | Source. Only the sizes were compared with the module |
| Header of received packets, events | Source only |
| `reserved` bit that marks a login as not encrypted | Source, where stock uses it. Its meaning is a guess |
| Received data comes marked as encrypted, and decrypted | Seen on the phone: Linux would drop it otherwise |
| That mark also means "checked, and not an old one" | Guess. Stock acts as if |
| The answer to a question after a key shows that the key is set | Guess, from commands being carried out in order |

So everything that decides on transmit power or channels is proven from the module.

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
| `0x4a` limits per country | 20 dBm on channels 1 to 14, as stock sends for European countries |
| `0x36` limits on channels 1 and 11 | Bytes 199 to 201, as byte 198 is 1 |
| `0x3d` bands | Zeros: no 5 GHz |

The MAC address is at 4. The last byte of `0x36` says whether channels 12 and 13 are allowed.

- **Country:** stock's table of limits has `DE`, `LV` and so on, but not `EU`. For that one it sends no limits. In the
  source, all 27 countries of the EU have 20 dBm in it for 2.4 GHz, so the driver says `DE`.
- **Refused calibrations:** with byte 468 set, stock also sends `0xc9`, 200 bytes of power offsets from 268. With
  bit 27 of the number at 124 set and the number at 80 zero, stock works that number out. Neither is
  so on this phone. Nobody has understood them, so driver and extractor refuse both.
- **Left out:** after `0x4a` stock sends a list of channels where it only listens while scanning. We set none.

## Other facts
- **Serial port to the processor** (`BTIF`, `0x1100e000`): gate 12 in the same register as the other
  slow devices. 16 bytes out, 8 in. The driver works without DMA.
- **STP**, on top of it: header `{0x80 | seq << 3 | ack, type << 4 | len >> 8, len, sum}`, data,
  CRC-16. Types: 0 Bluetooth, 1 FM, 2 GPS, 3 Wi-Fi, 4 commands for the block, 5 crash, 6 log. Until the
  driver asks for reliable mode, there are no sums and no acknowledgements.
- **Bluetooth, FM and GPS** use that port for everything. Each adds its type in `stp_received()`.
- **Sleep** of the block's processor is left out. Worth a look if Wi-Fi draws much while idle.
