# maphone

Building a tiny Linux system from scratch for an old Blackview A30 phone, for fun.

The idea: start with the phone's stock Linux 3.18.79 kernel, replace all of
Android above it with BusyBox and our own `init`, then replace the kernel too.

| | |
|---|---|
| Phone | Blackview A30, Android 8.1.0, build `Blackview_A30_V2.9_20181204` |
| Chip | MediaTek MT6580, 4x Cortex-A7, ARMv7 (32-bit) |
| Memory / storage | 2 GB RAM, 16 GB eMMC |
| Screen | 540x1132 |

**Status:** it runs Linux 7.4 with a 2.0 MB kernel, our own `init`, and a program that
draws a circle where you tap. The phone starts it by itself. See
[docs/new-kernel.md](docs/new-kernel.md).

- [docs/device.md](docs/device.md): what we know about the hardware and software
- [docs/plan.md](docs/plan.md): steps, risks and open questions
- [docs/backup.md](docs/backup.md): how the phone was backed up
- [docs/build.md](docs/build.md): how to build it all from a fresh clone
- [docs/new-kernel.md](docs/new-kernel.md): the current kernel and what works
- [docs/gpu.md](docs/gpu.md): trying the graphics chip, with a turning cube
- [docs/drivers.md](docs/drivers.md): the queue of missing drivers and how they get done
- [docs/maphos.md](docs/maphos.md): how to use maphOS on the laptop, in a made-up world that calls and texts
- [docs/log.md](docs/log.md): what was done, in order
- [roadmap/masterplan.md](roadmap/masterplan.md): maphOS, the phone system planned on top of all this
- [device-info/](device-info/): raw output from the phone, serial and IMEIs redacted

## Licence

- Our own code: [GPL-3.0-only](LICENSE).
- Everything in `kernel/`: [GPL-2.0-only](kernel/LICENSE), the same as Linux, which it is a part of.
- A file that names another licence has that one.

Until 2027-01-02 all of it was GPL-2.0-only. `device-info/` is output from the phone and
is there for reference.
