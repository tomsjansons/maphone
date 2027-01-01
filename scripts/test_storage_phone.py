#!/usr/bin/env python3
"""Restart the phone again and again while it writes to userdata, and check its files each time.

Usage: tools/venv/bin/python scripts/test_storage_phone.py clean|watchdog ROUNDS [SUSPEND_SECONDS]

Needs a test build with the part "userdata" on the phone, and "storage" ready. "clean" uses
reboot, "watchdog" stops feeding the watchdog, so the phone is cut off in the middle of writing.
With SUSPEND_SECONDS it also sleeps that long while programs write, before each restart.
What was synced must be there afterwards. Stops at the first fault and leaves the phone as it is.
"""
import re
import subprocess
import sys
import time
from pathlib import Path

from try_kernel import OURS, port_of, present, wait

RUN = Path(__file__).with_name("run_on_phone.py")
GUARD = "/sys/bus/platform/devices/11120000.mmc/write_guard"
BAD = "EXT4-fs error|EXT4-fs warning|I/O error, dev mmcblk0p24|last moment|refused CMD2|recovery failed|stuck"


def phone(command, tries=1):
    for left in reversed(range(tries)):
        done = subprocess.run([sys.executable, RUN, command], capture_output=True, text=True)
        if done.returncode == 0:
            return done.stdout
        if left:
            time.sleep(2)
    sys.exit(f"FAIL: {command}: {done.stdout}{done.stderr}")


def value(path):
    return int(phone(f"cat {path}", 3))


def come_back(seconds):
    """Wait until the phone went away and is there again."""
    if not wait(lambda: not present(OURS), seconds):
        sys.exit("FAIL: the phone did not go away")
    if not wait(lambda: port_of(OURS), 120):
        sys.exit("LOST: wait a few minutes and look for the phone on USB again")
    time.sleep(2)


def check():
    phone("touch /tmp/keep", 5)
    if not wait(lambda: "not started" not in phone("storage", 3), 60):
        sys.exit("FAIL: the storage never got ready")
    state = phone("storage; cat /tmp/storage.check", 3)
    if not state.startswith("ready"):
        sys.exit(f"FAIL: {state}")
    wrong = phone("cd /root; [ ! -e sums ] || sha1sum -c sums 2>&1 | grep -v ': OK$'; true", 3).strip()
    if wrong:
        sys.exit(f"FAIL: {wrong}")
    found = phone(f"dmesg | grep -E '{BAD}'; true", 3).strip()
    if found:
        sys.exit(f"FAIL: in dmesg: {found}")
    return "recovered" if "recover" in state else "clean"


def healthy():
    """Not below 3.7 V, and not above 60 degrees."""
    volts = value("/sys/class/power_supply/battery/voltage_now") // 1000
    if volts < 3700:
        sys.exit(f"battery at {volts} mV, stopping")
    while (heat := value("/sys/class/thermal/thermal_zone0/temp") // 1000) > 60:
        print(f"{heat} degrees, waiting", flush=True)
        time.sleep(30)
    return f"{heat} degrees, {volts} mV"


def main():
    if len(sys.argv) not in (3, 4) or sys.argv[1] not in ("clean", "watchdog"):
        sys.exit(__doc__)
    how, rounds, nap = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) == 4 else 0
    print(f"start: {check()}", flush=True)
    for n in range(1, rounds + 1):
        state = healthy()
        mark = f"{how}{int(time.time())}"
        phone(f"cd /root; rm -f busy*; head -c 2000000 /dev/urandom >{mark}; sha1sum {mark} >>sums; sync")
        for job in range(4):
            phone(f"(i=0; while :; do head -c 300000 /dev/urandom >/root/busy{job}$((i % 9)); i=$((i + 1)); "
                  "[ $((i % 7)) != 0 ] || sync; done) >/dev/null 2>&1 &")
        if nap:
            phone(f"(sleep 1; suspend {nap}) >/tmp/nap 2>&1 &")
            come_back(20)
            failed = phone("cat /tmp/nap", 5).strip()
            if failed:
                sys.exit(f"FAIL: suspend: {failed}")
        guard = dict(re.findall(r"(\w+): (.*)", phone(f"cat {GUARD}", 3)))
        if int(guard["lowest"]) < 5718016 or int(guard["highest"]) > 30452735:
            sys.exit(f"STOP: a write outside userdata: {guard}")
        if how == "clean":
            phone("(sleep 1; reboot) >/dev/null 2>&1 &")
            come_back(30)
        else:
            # Test builds stop feeding it a minute after the start, if this file is gone
            phone("rm /tmp/keep")
            come_back(110)
        result = check()
        print(f"{n}: {result}, {guard['writes']} writes before, {state}", flush=True)
        if how == "clean" and result != "clean":
            sys.exit("FAIL: that was not a clean stop")
    print(f"OK: {rounds} times {how}{f', each after {nap} s of sleep' if nap else ''}")


if __name__ == "__main__":
    main()
