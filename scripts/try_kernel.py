#!/usr/bin/env python3
"""Put an image in the phone's recovery partition, start it, and see what happens.

Usage: tools/venv/bin/python scripts/try_kernel.py IMAGE [SECONDS]

Needs no button presses as long as the phone is running our system, is in
fastboot, or restarts by itself. Ends with one of:
  UP     our USB serial port appeared
  DIED   the phone restarted; it is caught and left in fastboot, and the
         kernel's last messages are saved next to the image as IMAGE.log
  LOST   nothing seen for SECONDS (default 90); it may need a long press on Power
"""
import subprocess
import sys
import time
from pathlib import Path

import serial
import usb.core
from serial.tools import list_ports

from enter_fastboot import request_fastboot
from preloader import Preloader

FASTBOOT_TOOL = Path.home() / "Android/Sdk/platform-tools/fastboot"
FASTBOOT, PRELOADER, OURS = (0x0BB4, 0x0C01), (0x0E8D, 0x2000), (0x0E8D, 0x2007)
LOG_ADDRESS, LOG_SIZE = 0x83F10000, 0x10000  # start of the stock pstore area


def present(ident):
    return usb.core.find(idVendor=ident[0], idProduct=ident[1]) is not None


def port_of(ident):
    return next((p.device for p in list_ports.comports() if (p.vid, p.pid) == ident), None)


def wait(condition, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if condition():
            return True
        time.sleep(0.05)
    return False


def catch_preloader(seconds):
    """Send the phone to fastboot at its next restart, or a later one if missed."""
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        device = port_of(PRELOADER)
        if device:
            try:
                with serial.Serial(device, 115200, timeout=0.05) as port:
                    accepted = request_fastboot(port)
                print(f"  preloader {'accepted' if accepted else 'ignored'} the request", flush=True)
                if accepted and wait(lambda: present(FASTBOOT), 15):
                    return True
            except OSError as error:  # not ready yet, or gone already
                print(f"  {error}", flush=True)
        time.sleep(0.05)
    return False


def rescue(log):
    """After a crash: save the kernel's messages, then restart cleanly."""
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        device = port_of(PRELOADER)
        if device:
            try:
                with serial.Serial(device, 115200, timeout=0.05) as port:
                    phone = Preloader(port)
                    phone.connect()
                    phone.stop_watchdog()
                    print(f"  watchdog status {phone.read(0x1000700C, 1)[::-1].hex()}", flush=True)
                    try:
                        data = b"".join(phone.read(LOG_ADDRESS + at, 256)
                                        for at in range(0, LOG_SIZE, 1024))
                        log.write_bytes(data)
                        print(f"  saved {len(data)} bytes of kernel messages to {log}", flush=True)
                    except OSError as error:
                        print(f"  could not read the messages: {error}", flush=True)
                    phone.software_restart()
                return wait(lambda: not present(PRELOADER), 10)
            except OSError as error:
                print(f"  {error}", flush=True)
        time.sleep(0.05)
    return False


def fastboot(*args):
    done = subprocess.run([FASTBOOT_TOOL, *args], capture_output=True, text=True, timeout=60)
    print("  " + (done.stdout + done.stderr).strip().replace("\n", "\n  "), flush=True)
    if done.returncode:
        sys.exit("fastboot failed")


def to_fastboot():
    if present(FASTBOOT):
        return
    if port_of(OURS):
        print("restarting our system into fastboot", flush=True)
        with serial.Serial(port_of(OURS), 115200, timeout=1) as port:
            port.write(b"\x03\nreboot -f\n")
            time.sleep(0.5)
    if not catch_preloader(60):
        sys.exit("could not get the phone into fastboot")


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    image, seconds = Path(sys.argv[1]), float(sys.argv[2]) if len(sys.argv) == 3 else 90
    if image.stat().st_size > 16 << 20 or image.read_bytes()[:8] != b"ANDROID!":
        sys.exit(f"{image} is not a boot image that fits in recovery")
    to_fastboot()
    fastboot("flash", "recovery", str(image))
    fastboot("oem", "reboot-recovery")
    # The restart passes through the preloader once. Let that one go by.
    if not wait(lambda: present(PRELOADER), 30) or not wait(lambda: not present(PRELOADER), 30):
        sys.exit("LOST: the phone did not restart")
    start = time.monotonic()
    print("the bootloader is starting the image", flush=True)
    result = []

    def changed():
        if present(OURS):
            result.append("UP")
        elif present(PRELOADER):
            result.append("DIED")
        return bool(result)

    if not wait(changed, seconds):
        sys.exit(f"LOST: nothing on USB for {seconds:.0f} seconds")
    after = time.monotonic() - start
    if result[0] == "DIED":
        caught = rescue(image.with_suffix(".log")) and catch_preloader(60)
        print(f"DIED after {after:.1f} s, " + ("now in fastboot" if caught else "NOT caught"))
        sys.exit(2 if caught else 3)
    print(f"UP after {after:.1f} s")


if __name__ == "__main__":
    main()
