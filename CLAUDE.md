# maphone

Custom mini Linux for a Blackview A30 (MT6580). Read `docs/device.md` and
`docs/plan.md` before acting. Record what was done in `docs/log.md`.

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

## Tools
- Building: `docs/build.md`. `kernel/linux` is a pinned submodule; never commit in it.
  Get it with `scripts/setup_kernel.sh`, not with `git submodule update`.
- mtkclient: run it as described in `docs/backup.md`, from `backup/a30`
- adb and fastboot: `~/Android/Sdk/platform-tools/` (not on PATH)
- The adb server may stop between agent commands. The laptop is authorised, so
  it reconnects by itself.
- `adb shell` runs as uid 2000 with SELinux enforcing. There is no root, so it
  cannot read block devices.
- Plug the phone straight into the laptop. It never showed up through the hub.
