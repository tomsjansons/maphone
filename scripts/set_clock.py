#!/usr/bin/env python3
"""Set the phone's clock from the laptop's, over USB serial.

Usage: tools/venv/bin/python scripts/set_clock.py [--check]

Sets the system time and the clock in the power chip, which keeps running when the
phone restarts. Both hold UTC. --check changes nothing. Either way it ends with how
far each is from the laptop's clock, in seconds, where + means ahead.
"""
import re
import sys
import time

import serial
from serial.tools import list_ports

PHONE = (0x0E8D, 0x2007)


def ask(port, command, pattern, seconds=5):
    """Run a command, and return the match and the laptop's time when it arrived."""
    port.reset_input_buffer()
    port.write(command.encode() + b"\n")
    seen, deadline = b"", time.monotonic() + seconds
    while time.monotonic() < deadline:
        seen += port.read(port.in_waiting or 1)
        found = re.search(pattern, seen)
        if found:
            return found, time.time()
    sys.exit(f"no answer to {command!r}, got: {seen!r}")


def main():
    if sys.argv[1:] not in ([], ["--check"]):
        sys.exit(__doc__)
    device = next((p.device for p in list_ports.comports() if (p.vid, p.pid) == PHONE), None)
    if not device:
        sys.exit("the phone's USB serial port is not there")
    with serial.Serial(device, 115200, timeout=0.02, write_timeout=5) as port:
        port.write(b"\x03\n")  # drop anything half typed
        time.sleep(0.3)
        if not sys.argv[1:]:
            second = int(time.time()) + 2
            port.write(f"date -u -s @{second}".encode())
            time.sleep(max(0, second - time.time()))
            # hwclock waits for the right moment to write, as the chip has whole seconds
            ask(port, " >/dev/null && hwclock -u -w; echo SE''T:$?", rb"SET:0")
        found, arrived = ask(port, "adjtimex | grep tv_; echo EN''D",
                             rb"tv_sec: +(\d+)\s+time.tv_usec: +(\d+)[^E]*END")
        system = int(found[1]) + int(found[2]) / 1e6 - arrived
        # Wait for the chip to reach its next second, and see when that arrives here
        found, arrived = ask(port, "a=$(cat /sys/class/rtc/rtc0/since_epoch); b=$a; n=0; "
                             "while [ $b = $a ] && [ $n -lt 2000 ]; do n=$((n+1)); "
                             "b=$(cat /sys/class/rtc/rtc0/since_epoch); "
                             "done; echo RT''C:$b.", rb"RTC:(\d+)\.")
        chip = int(found[1]) - arrived
    print(f"system {system:+.2f} s, power chip {chip:+.2f} s")


if __name__ == "__main__":
    main()
