#!/usr/bin/env python3
"""Put an image in the phone's recovery partition, start it, and see what happens.

Usage: tools/venv/bin/python scripts/try_kernel.py IMAGE [SECONDS]
       tools/venv/bin/python scripts/try_kernel.py IMAGE --leave    start it and don't watch, for
                                                                    an image that crashes on purpose

Needs no button presses as long as the phone is running our system, is in
fastboot, or restarts by itself. Ends with one of:
  UP     our USB serial port appeared; the phone's clock is set from the laptop's
  DIED   the phone restarted; it is caught and left in fastboot, and the
         kernel's last messages are saved next to the image as IMAGE.log
  LOST   nothing seen for SECONDS (default 90); it may need a long press on Power
"""
import struct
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
LOG_ADDRESS, LOG_SIZE = 0x83F10000, 0x10000  # see ramoops in kernel/blackview-a30.dts


def present(ident):
    return usb.core.find(idVendor=ident[0], idProduct=ident[1]) is not None


def port_of(ident):
    try:
        return next((p.device for p in list_ports.comports() if (p.vid, p.pid) == ident), None)
    except (TypeError, ValueError, OSError):  # one of them went away while we looked
        return None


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


def clean_restart():
    """After a crash, restart in a way the bootloader doesn't treat as a crash."""
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        device = port_of(PRELOADER)
        if device:
            try:
                with serial.Serial(device, 115200, timeout=0.05) as port:
                    phone = Preloader(port)
                    phone.connect()
                    phone.software_restart()
                return wait(lambda: not present(PRELOADER), 10)
            except OSError as error:
                print(f"  {error}", flush=True)
        time.sleep(0.05)
    return False


def start_ram_reader(target):
    """Waits for the next restart, saves the log area, then restarts cleanly."""
    return subprocess.Popen(
        [sys.executable, str(Path(__file__).with_name("read_ram.py")),
         hex(LOG_ADDRESS), hex(LOG_SIZE), str(target)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")


def readable(raw):
    """The log area is a 12 byte header and a ring of text. Return it in order."""
    magic, start, size = struct.unpack_from("<III", raw)
    if magic != 0x43474244:
        return f"(no log found, the area starts with {raw[:12].hex()})\n"
    ring = raw[12:12 + size]
    if size == len(raw) - 12:
        ring = ring[start:] + ring[:start]
    return ring.decode(errors="replace")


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
    image, seconds = Path(sys.argv[1]), 90
    leave = sys.argv[2:] == ["--leave"]
    if len(sys.argv) == 3 and not leave:
        seconds = float(sys.argv[2])
    if image.stat().st_size > 16 << 20 or image.read_bytes()[:8] != b"ANDROID!":
        sys.exit(f"{image} is not a boot image that fits in recovery")
    to_fastboot()
    fastboot("flash", "recovery", str(image))
    fastboot("oem", "reboot-recovery")
    if leave:
        return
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

    log = image.with_suffix(".log")
    log.unlink(missing_ok=True)
    raw = image.with_suffix(".ram")
    raw.unlink(missing_ok=True)
    reader = start_ram_reader(raw)
    if not wait(changed, seconds):
        reader.kill()
        sys.exit(f"LOST: nothing on USB for {seconds:.0f} seconds")
    after = time.monotonic() - start
    if result[0] == "UP":
        reader.kill()
    else:
        print(f"DIED after {after:.1f} s", flush=True)
        try:
            reader.communicate(timeout=25)
        except subprocess.TimeoutExpired:
            reader.kill()
        if raw.exists():
            log.write_text(readable(raw.read_bytes()))
            print(f"  kernel messages saved to {log}", flush=True)
        else:
            print("  could not read the kernel messages", flush=True)
            clean_restart()
        caught = catch_preloader(60)
        print("now in fastboot" if caught else "NOT caught")
        sys.exit(2 if caught else 3)
    print(f"UP after {after:.1f} s")
    # Tell our init that the shell can be reached, or it restarts the phone.
    time.sleep(2)
    done = subprocess.run([sys.executable, str(Path(__file__).with_name("run_on_phone.py")),
                           "touch /tmp/keep; uname -r"], capture_output=True, text=True, timeout=60)
    print("shell: " + (done.stdout or done.stderr).strip().splitlines()[-1])
    # Reading the RAM after a crash resets the clock in the power chip.
    try:
        done = subprocess.run([sys.executable, str(Path(__file__).with_name("set_clock.py"))],
                              capture_output=True, text=True, timeout=60)
        print("clock: " + (done.stdout or done.stderr).strip().splitlines()[-1])
    except subprocess.TimeoutExpired:
        print("clock: not set, no answer")


if __name__ == "__main__":
    main()
