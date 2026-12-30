#!/usr/bin/env python3
"""Copy a file into the phone's RAM over USB serial and check it arrived intact.

Usage: tools/venv/bin/python scripts/push_to_phone.py build/tap /tmp/tap
"""
import base64
import gzip
import hashlib
import subprocess
import sys
import time
from pathlib import Path

import serial
from serial.tools import list_ports

PHONE = (0x0E8D, 0x2007)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    data, target = Path(sys.argv[1]).read_bytes(), sys.argv[2]
    device = next((p.device for p in list_ports.comports() if (p.vid, p.pid) == PHONE), None)
    if not device:
        sys.exit("the phone's USB serial port is not there")
    text = base64.encodebytes(gzip.compress(data, 9))
    with serial.Serial(device, 115200, timeout=0.2, write_timeout=30) as port:
        port.write(b"\x03\nstty -echo\n")
        time.sleep(0.3)
        # Write under another name first, so a running program can be replaced.
        port.write(f"base64 -d <<'EOF' | gunzip >{target}.new\n".encode() + text + b"EOF\n")
        port.write(f"chmod 755 {target}.new; mv {target}.new {target}; stty echo\n".encode())
        port.flush()
        while port.read(4096):  # let the shell catch up
            pass
    check = [sys.executable, str(Path(__file__).with_name("run_on_phone.py")), f"sha256sum {target}"]
    answer = subprocess.run(check, capture_output=True, text=True)
    if hashlib.sha256(data).hexdigest() not in answer.stdout:
        sys.exit(f"{target} did not arrive intact: {answer.stdout}{answer.stderr}")
    print(f"{target}: {len(data)} bytes, hash matches")


if __name__ == "__main__":
    main()
