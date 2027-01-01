"""Talk to the phone's first-stage loader over USB.

It listens for a moment at every start, before the bootloader runs. It can hand
over to fastboot, or read and write memory. Used by try_kernel.py.

Why memory access matters: after a watchdog restart the bootloader assumes a crash
and goes straight to Android, ignoring fastboot requests and the note in `para`
(function at 0x1f04 in lk, checking the RAM console's watchdog status). Asking the
chip for a software restart from here clears that. Our launcher.S also prevents it, for
images that get that far.
"""
import struct
import time

WATCHDOG = 0x10007000


class Preloader:
    def __init__(self, port):
        self.port = port

    def _read(self, count, seconds=2):
        data, deadline = b"", time.monotonic() + seconds
        while len(data) < count and time.monotonic() < deadline:
            data += self.port.read(count - len(data))
        if len(data) < count:
            raise OSError(f"wanted {count} bytes, got {data!r}")
        return data

    def _echo(self, data):
        self.port.write(data)
        answer = self._read(len(data))
        if answer != data:
            raise OSError(f"sent {data.hex()}, got {answer.hex()} back")

    def _status(self):
        status, = struct.unpack(">H", self._read(2))
        if status > 0xFF:
            raise OSError(f"refused with status {status:#x}")

    def connect(self):
        """Switch to command mode. The phone may still be sending READY."""
        # The first byte is often swallowed, so repeat it until it is answered.
        deadline = time.monotonic() + 2
        while b"\x5f" not in self.port.read(64):
            if time.monotonic() > deadline:
                raise OSError("no answer to the connect sequence")
            self.port.write(b"\xa0")
        for byte in b"\x0a\x50\x05":
            self.port.write(bytes([byte]))
            while self.port.read(1) != bytes([byte ^ 0xFF]):
                if time.monotonic() > deadline:
                    raise OSError(f"no answer to connect byte {byte:#x}")

    def read(self, address, words):
        self._echo(b"\xd1")
        self._echo(struct.pack(">I", address))
        self._echo(struct.pack(">I", words))
        self._status()
        values = struct.unpack(f">{words}I", self._read(words * 4, 10))
        self._status()
        return struct.pack(f"<{words}I", *values)

    def write(self, address, value):
        self._echo(b"\xd4")
        self._echo(struct.pack(">I", address))
        self._echo(struct.pack(">I", 1))
        self._status()
        self._echo(struct.pack(">I", value))
        self._status()

    def stop_watchdog(self):
        self.write(WATCHDOG, 0x22000000)

    def software_restart(self):
        self.write(WATCHDOG, 0x22000014)  # reset the whole phone, no button needed
        try:
            self.write(WATCHDOG + 0x14, 0x1209)
        except OSError:
            pass  # it restarts before it can answer
