# wifi
The command that connects the phone to a Wi-Fi. How to use it: [docs/radio.md](../../../docs/radio.md#using-wi-fi).

**Handles:** checking name and password, the supplicant's settings, the list of networks, staying connected, switching
off before the phone sleeps and back on after it, address and name servers.

**Does not handle:**
- The login itself, encryption and picking an access point: `wpa_supplicant`.
- Scanning and moving packets: the driver `mt6580` and its firmware.
- Keeping the login over a restart. It is in memory only.
- More than one network.
- When to sleep: [autosleep](../autosleep/README.md).
- Keeping others in the Wi-Fi out: `rootfs/init` and `src/usb_login.c`.

`core.sh` is the pure part. `rootfs/bin/wifi` runs the programs around it, and `rootfs/bin/wifi-event` reacts to what they
report. `scripts/fuzz_shell_cores.py` tests the core, `scripts/test_wifi_emulator.sh` everything together.
