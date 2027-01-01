#!/usr/bin/env python3
"""Copy a file into the phone's RAM and check it arrived intact.

Usage: tools/venv/bin/python scripts/push_to_phone.py build/tap /tmp/tap

Uses the network over USB if the laptop has its address on it, else USB serial.
Commands always go over serial.
"""
import base64
import gzip
import hashlib
import socket
import subprocess
import sys
import time
from pathlib import Path

import serial
from serial.tools import list_ports

PHONE = (0x0E8D, 0x2007)
PHONE_IP, LAPTOP_IP, TCP_PORT = "10.213.77.1", "10.213.77.2", 7000


def wait_for(port, word, seconds):
    seen, deadline = b"", time.monotonic() + seconds
    while word not in seen and time.monotonic() < deadline:
        seen += port.read(port.in_waiting or 1)
    return word in seen


def over_network(port, data, target):
    """Return False if the phone can't be reached this way."""
    try:
        # Without the address, connecting would try some other network
        socket.create_server((LAPTOP_IP, 0)).close()
    except OSError:
        return False
    listen = f"nc -l -s {PHONE_IP} -p {TCP_PORT}"
    # An interrupted run may have left one behind, writing to another file
    port.write(f"pkill -f '{listen}'; echo CLE''AR\n".encode())
    if not wait_for(port, b"CLEAR", 5):
        return False
    port.write(f"{listen} </dev/null >{target} &\n".encode())
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        try:
            with socket.create_connection((PHONE_IP, TCP_PORT), 1, (LAPTOP_IP, 0)) as link:
                link.settimeout(60)
                link.sendall(data)
            port.write(b"wait $!\n")  # some of it is still on its way
            return True
        except ConnectionRefusedError:  # not listening yet
            time.sleep(0.05)
        except OSError as error:
            print(f"network: {error}")
            break
    port.write(b"kill $!\n")
    return False


def over_serial(port, data, target):
    text = base64.encodebytes(gzip.compress(data, 9))
    # Without PS2= the shell answers every line with a prompt. Nobody reads those while
    # we write, so after about 480 KB both sides would wait for each other. It must be a
    # line of its own, or it only counts after the data.
    port.write(f"PS2=\nbase64 -d <<'EOF' | gunzip >{target}\n".encode() + text + b"EOF\nPS2='> '\n")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    data, target = Path(sys.argv[1]).read_bytes(), sys.argv[2]
    device = next((p.device for p in list_ports.comports() if (p.vid, p.pid) == PHONE), None)
    if not device:
        sys.exit("the phone's USB serial port is not there")
    with serial.Serial(device, 115200, timeout=0.2, write_timeout=30) as port:
        port.write(b"\x03\nstty -echo\n")
        time.sleep(0.3)
        # Write under another name first, so a running program can be replaced.
        way = "network"
        if not over_network(port, data, target + ".new"):
            way = "serial"
            over_serial(port, data, target + ".new")
        # Split marker, in case the shell still echoes what we type
        port.write(f"chmod 755 {target}.new; mv {target}.new {target}; stty echo; echo DO''NE\n".encode())
        if not wait_for(port, b"DONE", 60):
            port.write(b"\x03\nstty echo\n")  # give the shell back
    check = [sys.executable, str(Path(__file__).with_name("run_on_phone.py")), f"sha256sum {target}"]
    answer = subprocess.run(check, capture_output=True, text=True)
    if hashlib.sha256(data).hexdigest() not in answer.stdout:
        sys.exit(f"{target} did not arrive intact: {answer.stdout}{answer.stderr}")
    print(f"{target}: {len(data)} bytes over {way}, hash matches")


if __name__ == "__main__":
    main()
