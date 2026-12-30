#!/usr/bin/env python3
"""Start the phone in fastboot mode without pressing buttons.

Usage: tools/venv/bin/python scripts/enter_fastboot.py
Start it, then plug in the powered-off phone.

The preloader repeats READY over USB for a moment after power-on. Answering
FASTBOOT makes it start the bootloader in fastboot mode. Writes nothing to flash.
"""
import sys
import time

import serial
from serial.tools import list_ports

PRELOADER = (0x0E8D, 0x2000)
WAIT_SECONDS = 1800


def request_fastboot(port):
    """Return True once the preloader confirms with FASTBOOT spelled backwards."""
    seen = b""
    deadline = time.monotonic() + 5
    asked = False
    while time.monotonic() < deadline:
        seen += port.read(64)
        if b"TOOBTSAF" in seen:
            port.write(b"DISCONNECT")
            return True
        if b"READY" in seen and not asked:
            port.write(b"FASTBOOT")
            asked = True
    print(f"no confirmation, the phone sent {seen!r}")
    return False


def main():
    print("waiting for the phone: plug it in powered off, no buttons", flush=True)
    deadline = time.monotonic() + WAIT_SECONDS
    while time.monotonic() < deadline:
        for info in list_ports.comports():
            if (info.vid, info.pid) != PRELOADER:
                continue
            try:
                with serial.Serial(info.device, 115200, timeout=0.05) as port:
                    if request_fastboot(port):
                        print("the phone accepted, fastboot is starting", flush=True)
                        return
            except OSError as error:  # not ready yet, or unplugged
                print(f"{info.device}: {error}", flush=True)
        time.sleep(0.05)
    sys.exit("gave up waiting")


if __name__ == "__main__":
    main()
