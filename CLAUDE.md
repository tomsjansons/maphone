# maphone

Custom mini Linux for a Blackview A30 (MT6580). Read `docs/device.md` and
`docs/plan.md` before acting. For maphOS, the phone system on top, read
`roadmap/masterplan.md`. Record what was done in `docs/log.md`.

## Rules
- The phone holds no personal data (it was an app testing device), so wiping
  userdata is fine. Still say so before running a step that wipes it.
- Do not write to the phone's flash or unlock the bootloader until the backup in
  `docs/plan.md` exists and has been verified.
- Never write to `preloader_a`, `preloader_b`, `lk`, `nvram`, `nvdata`,
  `protect1`, `protect2` or `proinfo` without the user's explicit go-ahead.
- Test our images in `recovery`. Leave `boot` alone.
- Never commit partition dumps, the IMEIs or the serial. Dumps go in `backup/`,
  which is gitignored.

## Code
For everything but the kernel, which follows Linux's own rules. Programs from before 2027-01-02 follow when
somebody works on them. Reasons and details: `roadmap/masterplan.md`, "How we write code".
- Split code into modules, each with one clear purpose.
- Each module has a README: what it is for, what it handles, and what it does not handle.
- Each module has a pure core and a thin wrapper for input and output. In the core: no I/O, no randomness,
  no time. Identical inputs always give identical outputs. Hand time and random values in as inputs.
- Fuzz every core. What fuzzing finds becomes a normal test.

## Tools
- Building: `docs/build.md`. `kernel/linux` is a pinned submodule; never commit in it.
  Get it with `scripts/setup_kernel.sh`, not with `git submodule update`.
- maphOS on the laptop: `docs/maphos.md` says how to start it, try things, and write a scenario
- mtkclient: run it as described in `docs/backup.md`, from `backup/a30`
- adb and fastboot: `~/Android/Sdk/platform-tools/` (not on PATH)
- The adb server may stop between agent commands. The laptop is authorised, so
  it reconnects by itself.
- `adb shell` runs as uid 2000 with SELinux enforcing. There is no root, so it
  cannot read block devices.
- Plug the phone straight into the laptop. It never showed up through the hub.
