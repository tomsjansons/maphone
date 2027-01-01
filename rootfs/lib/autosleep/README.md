# autosleep
Decides when the phone goes to sleep by itself.

**Handles:** sleeping when the screen has been off for the seconds in `/etc/autosleep`, and nothing needs the phone:
no cable, no sound, no traffic over Wi-Fi. Rarer attempts when the phone can't sleep.

"Traffic" is one packet or more **sent** per second, on average over a pause. A download counts, as each part that
arrives is confirmed. What others in the Wi-Fi send to everybody doesn't, as the phone doesn't answer.

**Does not handle:**
- Going to sleep, waking, and the alarm: `rootfs/bin/suspend`.
- The screen: `acpid` and `rootfs/bin/screen`.
- Work that neither sends nor plays, such as a long calculation. Use `echo 0 >/etc/autosleep` for that.
- A connection that is open but quiet for the whole time. It sleeps, and the other side may give up.

`core.sh` is the pure part. `rootfs/bin/autosleep` reads the state of the phone, asks it, and runs `suspend`.
`scripts/fuzz_shell_cores.py` tests it.
