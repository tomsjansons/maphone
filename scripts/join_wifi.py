#!/usr/bin/env python3
"""Join a Wi-Fi network from the phone with a name and password kept in two files.

Usage: tools/venv/bin/python scripts/join_wifi.py NAME_FILE PASSWORD_FILE [hidden]

Sends both over the network on the USB cable into "wifi join" on the phone. Neither is
ever shown, on a command line, or stored on the phone outside its memory. Only the
question whether it worked comes back. By hand, just run "wifi join" on the phone.
"""
import socket
import sys
import time
from pathlib import Path

import serial
from push_to_phone import LAPTOP_IP, PHONE, PHONE_IP, wait_for
from serial.tools import list_ports

TCP_PORT = 7001


def main():
    hidden = " hidden" if sys.argv[3:] == ["hidden"] else ""
    if len(sys.argv) != 3 and not hidden:
        sys.exit(__doc__)
    lines = [Path(name).read_bytes().rstrip(b"\n") for name in sys.argv[1:3]]
    if any(b"\n" in line for line in lines):
        sys.exit("each file must have a single line")
    device = next((p.device for p in list_ports.comports() if (p.vid, p.pid) == PHONE), None)
    if not device:
        sys.exit("the phone's USB serial port is not there")
    with serial.Serial(device, 115200, timeout=0.2, write_timeout=30) as port:
        port.write(b"\x03\nstty -echo\n")
        time.sleep(0.3)
        port.write(f"nc -l -s {PHONE_IP} -p {TCP_PORT} </dev/null | wifi join{hidden}; "
                   "echo JOIN''ED:$?; stty echo\n".encode())
        deadline = time.monotonic() + 5
        while True:
            try:
                with socket.create_connection((PHONE_IP, TCP_PORT), 1, (LAPTOP_IP, 0)) as link:
                    link.sendall(b"".join(line + b"\n" for line in lines))
                break
            except OSError as error:
                if time.monotonic() > deadline:
                    port.write(b"\x03\nstty echo\n")
                    sys.exit(f"could not reach the phone over the cable: {error}")
                time.sleep(0.1)
        joined = wait_for(port, b"JOINED:0", 60)
        if not joined:
            port.write(b"\x03\nstty echo\n")
    print("joined" if joined else "not joined, see \"wifi status\" on the phone")
    sys.exit(not joined)


if __name__ == "__main__":
    main()
