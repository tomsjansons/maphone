#!/usr/bin/env python3
"""Run a command in the phone's shell over USB serial and print what it says.

Usage: tools/venv/bin/python scripts/run_on_phone.py 'uname -a'
For an interactive shell: tools/venv/bin/pyserial-miniterm --raw /dev/ttyACM0
"""
import re
import sys
import time

import serial
from serial.tools import list_ports

PHONE = (0x0E8D, 0x2007)
TIMEOUT = 20


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    device = next((p.device for p in list_ports.comports() if (p.vid, p.pid) == PHONE), None)
    if not device:
        sys.exit("the phone's USB serial port is not there")
    with serial.Serial(device, 115200, timeout=0.2, write_timeout=5) as port:
        port.write(b"\x03\n")  # drop anything half typed
        time.sleep(0.3)
        port.reset_input_buffer()
        # Split markers, so the echoed command line doesn't match them.
        port.write(f"echo BE''GIN; {sys.argv[1]}\necho EN''D:$?\n".encode())
        out, deadline = b"", time.monotonic() + TIMEOUT
        while b"END:" not in out and time.monotonic() < deadline:
            out += port.read(4096)
        out += port.read(64)
    text = re.sub(r"\x1b\[[0-9;]*[a-zA-Z]", "", out.decode(errors="replace").replace("\r", ""))
    if "BEGIN\n" not in text or "\nEND:" not in "\n" + text:
        sys.exit(f"no complete answer, got: {text!r}")
    body, status = text.split("BEGIN\n", 1)[1].rsplit("END:", 1)
    lines = body.rstrip("\n").split("\n")
    print("\n".join(lines[:-1]))  # the last line is the prompt with our echo
    sys.exit(int(status.split()[0]))


if __name__ == "__main__":
    main()
