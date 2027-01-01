# autosleep
Decides when the phone goes to sleep by itself.

**Handles:** sleeping when the screen has been off for the seconds in `/etc/autosleep`, and nothing needs the phone:
no cable, no sound, no traffic. Rarer attempts when the phone can't sleep.

"Traffic" is one packet or more **sent** per second, on average over a pause, over TCP connections or by UDP. A download
counts, as each part that arrives is confirmed. Pings and attempts to connect from others don't, so nobody in the Wi-Fi can
keep the phone awake with them.

**Does not handle:**
- Going to sleep, waking, and the alarm: `rootfs/bin/suspend`.
- The screen: `acpid` and `rootfs/bin/screen`.
- Work that neither sends nor plays, such as a long calculation. Use `echo 0 >/etc/autosleep` for that.
- Programs on the phone that talk to each other by TCP or UDP. They count as traffic too.
- A connection that is open but quiet for the whole time. It sleeps, and the other side may give up.

`core.sh` is the pure part. `rootfs/bin/autosleep` reads the state of the phone, asks it, and runs `suspend`.
`scripts/fuzz_shell_cores.py` tests it.
