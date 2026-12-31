# maphone

Building a tiny Linux system from scratch for an old Blackview A30 phone, for fun.

The idea: keep the phone's stock Linux 3.18.79 kernel, because it already has
drivers for this exact hardware, and replace all of Android above it with
BusyBox and our own `init`.

| | |
|---|---|
| Phone | Blackview A30, Android 8.1.0, build `Blackview_A30_V2.9_20181204` |
| Chip | MediaTek MT6580, 4x Cortex-A7, ARMv7 (32-bit) |
| Memory / storage | 2 GB RAM, 16 GB eMMC |
| Screen | 540x1132 |

**Status:** it boots. Our system runs from the `recovery` partition and gives a
root shell over USB. Nothing draws on the screen yet.

- [docs/device.md](docs/device.md): what we know about the hardware and software
- [docs/plan.md](docs/plan.md): steps, risks and open questions
- [docs/backup.md](docs/backup.md): how the phone was backed up
- [docs/new-kernel.md](docs/new-kernel.md): plan for replacing the stock kernel
- [docs/log.md](docs/log.md): what was done, in order
- [device-info/](device-info/): raw output from the phone, serial and IMEIs redacted
