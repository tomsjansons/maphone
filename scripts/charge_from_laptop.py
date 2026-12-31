#!/usr/bin/env python3
"""Charge an almost empty phone a little, controlled from the laptop over USB.

Usage: tools/venv/bin/python scripts/charge_from_laptop.py [TARGET_MILLIVOLTS]

The bootloader refuses to flash below 3.5 V, but charges only up to 3.45 V. This
holds the phone in mtkclient's helper and drives the power chip from there,
with the limits of our kernel's charging driver (mt6350-charger.c) or stricter.
The chip stops charging by itself within 4 seconds if this script stops.
Start this first, then let the phone restart. Ends with the phone in fastboot.
"""
import sys
import time
from pathlib import Path

import try_kernel as phone_usb

WRAPPER = 0x1000F000
PRELOADER_BACKUP = Path(__file__).resolve().parent.parent / "backup/a30/critical/preloader_a.bin"
MAX_MINUTES = 90
NTC = [(68237, -20), (53650, -15), (42506, -10), (33892, -5), (27219, 0), (22021, 5),
       (17926, 10), (14674, 15), (12081, 20), (10000, 25), (8315, 30), (6948, 35),
       (5834, 40), (4917, 45), (4161, 50), (3535, 55), (3014, 60)]


class PowerChip:
    def __init__(self, phone):
        self.phone = phone

    def _state(self):
        return int.from_bytes(self.phone.read(WRAPPER + 0xA0, 1), "little")

    def _wait(self, state):
        for _ in range(50):
            value = self._state()
            if value >> 16 & 7 == state:
                return value & 0xFFFF
        raise OSError(f"power chip wrapper is stuck in state {value:#x}")

    def read(self, register):
        self._wait(0)
        self.phone.write(WRAPPER + 0x9C, (register >> 1) << 16)
        value = self._wait(6)
        self.phone.write(WRAPPER + 0xA4, 1)
        return value

    def write(self, register, value):
        self._wait(0)
        self.phone.write(WRAPPER + 0x9C, 1 << 31 | (register >> 1) << 16 | value)

    def set(self, register, mask, value):
        self.write(register, self.read(register) & ~mask | value)

    def start_adc(self):
        for register, mask, value in (
                (0x04e, 0xA0, 0xA0), (0x10e, 0x20, 0x20),
                (0x756, 0x0F3C, 0x0514), (0x778, 0x8001, 0x8001),
                (0x768, 0x2, 0x2), (0x776, 0x3, 0x3),
                (0x754, 0x1C00, 0x0C00)):
            self.set(register, mask, value)

    def measure(self, channel, result, factor):
        """Return millivolts."""
        self.set(0x768, 0xC000, 0)
        self.set(0x758, 0x10, 0x10)
        self.set(0x76e, 1 << channel, 1 << channel)
        try:
            for _ in range(50):
                value = self.read(result)
                if value & 0x8000:
                    return (value & 0x7FFF) * 1800 * factor / 32768
            raise OSError("no measurement")
        finally:
            self.set(0x76e, 1 << channel, 0)

    def battery(self):
        return self.measure(7, 0x714, 4)

    def current(self):
        return (self.measure(6, 0x716, 4) - self.battery()) / 0.2

    def usb(self):
        return self.measure(4, 0x718, 1) * 369 / 39

    def temperature(self):
        mv = self.measure(5, 0x71a, 1)
        both = mv * 16900 / (1800 - mv) if mv < 1799 else 1e9
        ohm = both * 27000 / (27000 - both) if both < 26999 else 1e9
        if ohm >= NTC[0][0]:
            return NTC[0][1]
        for (r1, t1), (r2, t2) in zip(NTC, NTC[1:]):
            if ohm >= r2:
                return t2 + (ohm - r2) * (t1 - t2) / (r1 - r2)
        return NTC[-1][1]

    def feed(self):
        for step in ((0x1A, 0xF, 0), (0x1A, 0x100, 0x100), (0x1E, 1, 1), (0x1A, 0x10, 0x10),
                     (0x1E, 2, 2)):
            self.set(*step)

    def start(self):
        """Same steps as start_charging() in mt6350-charger.c: 4.20 V, 450 mA."""
        self.feed()
        for step in ((0x02, 0xF0, 0xA0), (0x2E, 0x2, 0), (0x00, 0x1, 0x1), (0x0C, 0xE, 0x2),
                     (0x0C, 0x1, 0x1), (0x08, 0xF, 12), (0x06, 0x1F, 0), (0x20, 0x8, 0),
                     (0x20, 0x4, 0x4), (0x2E, 0x4, 0x4), (0x0E, 0x1, 0x1), (0x0E, 0x2, 0),
                     (0x2E, 0x80, 0x80), (0x2C, 0x3F, 1), (0x2A, 0x7, 4), (0x2A, 0x70, 0x10),
                     (0x28, 0x7, 1), (0x28, 0x70, 0x20), (0x04, 0x8, 0x8), (0x2E, 0x40, 0x40),
                     (0x04, 0x2, 0x2), (0x00, 0x8, 0x8), (0x14, 0x10, 0x10), (0x00, 0x10, 0x10)):
            self.set(*step)

    def stop(self):
        for step in ((0x00, 0x8, 0), (0x00, 0x10, 0), (0x2E, 0x40, 0), (0x1E, 1, 0),
                     (0x1A, 0x10, 0), (0x1E, 2, 0)):
            self.set(*step)


def charge(chip, target):
    began = time.monotonic()
    while True:
        chip.stop()
        time.sleep(1)
        battery, temp, usb = chip.battery(), chip.temperature(), chip.usb()
        minutes = (time.monotonic() - began) / 60
        print(f"{minutes:5.1f} min: battery {battery:.0f} mV, {temp:.0f} C, USB {usb:.0f} mV",
              end="", flush=True)
        if battery >= target:
            print("  target reached")
            return
        if minutes > MAX_MINUTES:
            print("  out of time")
            return
        if not (3000 < battery < 4100 and 5 < temp < 42 and 4300 < usb < 6500
                and chip.read(0x00) & 0x20):
            print("  outside the safe range, not charging")
            return
        chip.start()
        until = time.monotonic() + 20
        while time.monotonic() < until:
            time.sleep(1)
            chip.feed()
        print(f", charging with {chip.current():.0f} mA", flush=True)
        if chip.battery() > 4150:
            print("battery voltage too high while charging, stopping")
            return


def open_helper():
    """Load mtkclient's helper, as read_ram.py does. The preloader itself refuses
    access to the power chip."""
    import logging
    import os
    import tempfile
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools/mtkclient"))
    from mtkclient.config.mtk_config import MtkConfig
    from mtkclient.Library.DA.mtk_da_handler import DaHandler
    from mtkclient.Library.mtk_class import Mtk
    from mtkclient.Library.Partitions.gpt import GptSettings
    # mtkclient drops device IDs here, and what it needs to reconnect to a helper
    # that is still running from the last try.
    folder = Path(tempfile.gettempdir()) / "maphone-helper"
    folder.mkdir(mode=0o700, exist_ok=True)
    os.chdir(folder)
    config = MtkConfig(loglevel=logging.WARNING)
    config.gpt_settings = GptSettings("0", "0", "0")
    config.gpt_file = None
    config.stock, config.reconnect, config.uartloglevel, config.logchannel = False, True, 2, "UART"
    config.write_preloader_to_file = config.generatekeys = config.readsocid = False
    config.enforcecrash = config.skipwdt = False
    # RAM settings, needed when the phone starts in BROM mode. Only our own will do.
    config.preloader = PRELOADER_BACKUP.read_bytes()
    phone = Mtk(config=config, loglevel=logging.WARNING)
    config.set_peek(phone.daloader.peek)
    handler = DaHandler(phone, logging.WARNING)
    phone = handler.connect(phone, ".")
    phone = handler.configure_da(phone) if phone else None
    if not phone:
        sys.exit("could not load the helper")
    return phone


class HelperMemory:
    """The two calls PowerChip needs, through the helper."""

    def __init__(self, phone):
        self.phone = phone

    def read(self, address, _words):
        data = self.phone.daloader.peek(address, 4, registers=True)
        if not data or len(data) != 4:
            raise OSError(f"can't read {address:#x}")
        return bytes(data[::-1])  # single registers arrive in the other byte order

    def write(self, address, value):
        if not self.phone.daloader.da.write_reg32(address, value):
            raise OSError(f"can't write {address:#x}")


def main():
    target = int(sys.argv[1]) if len(sys.argv) > 1 else 3700
    if not 3500 <= target <= 4000:
        sys.exit("the target must be between 3500 and 4000 mV")
    print("waiting for the phone to restart", flush=True)
    phone = open_helper()
    memory = HelperMemory(phone)
    chip = PowerChip(memory)
    memory.write(WRAPPER + 0xA4, 1)  # drop an answer nobody fetched
    print(f"power chip id {chip.read(0x100):#06x}", flush=True)
    chip.start_adc()
    try:
        charge(chip, target)
    finally:
        chip.stop()
        memory.write(0x10007000, 0x22000014)
        try:
            memory.write(0x10007014, 0x1209)
        except Exception:
            pass  # it restarts before it can answer
        phone.port.close()
    print("in fastboot" if phone_usb.catch_preloader(60) else "NOT caught")


if __name__ == "__main__":
    main()
