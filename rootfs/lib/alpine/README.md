# alpine
The command that runs Alpine Linux beside our own system. How to use it: [docs/device.md](../../../docs/device.md#alpine).

Our system in the RAM disk stays in charge. Alpine is a folder on `userdata`, `/data/alpine`, entered with `chroot`. It has its own
programs and settings, and shares with us the kernel, the devices, the network and `/root`.

**Handles:** installing a pinned version and checking its hash, preparing its folders, one group of processes with
a limit on memory, stopping it within 5 seconds, and refusing one that is damaged or half installed.

**Does not handle:**
- **Security.** `chroot` is no wall: root in Alpine is root on the phone, and can walk out. A sandbox is
  for maphOS to build, with Landlock, seccomp and control groups.
- Packages and their signatures: `apk`, inside.
- What runs in it. `/etc/maphone/start` and `stop`, inside, are the user's. They start OpenRC if it is installed, and nothing
  else. A service of our own can take their place.
- Whether to start it: [startup](../startup/README.md).

| File | |
|---|---|
| `core.sh` | The pure part, tested by `scripts/fuzz_shell_cores.py` |
| `release` | Version, address and hash |
| `phone` | Put into Alpine at each start, as `wifi`, `reboot` and so on: runs our programs from there |
| `start`, `stop`, `profile.sh` | Copied into Alpine when it is installed |

`rootfs/bin/alpine` is the rest, and `rootfs/bin/cable_shell` picks the shell for the login over the cable.
`scripts/test_alpine_emulator.py` tests all of it.
