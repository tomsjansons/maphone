#!/usr/bin/env python3
"""Check from the laptop that nobody in the Wi-Fi can reach anything on the phone.

Usage: sudo python3 -I scripts/check_wifi_closed.py PHONE_WIFI_ADDRESS

The laptop must be in the same Wi-Fi as the phone, and have the cable's network up. Start a
server on the phone first, which shows that the packets of this test arrive:

    nc -lk -p 9999 -e /bin/true

Sends only to the phone, and changes no setting of the laptop. It needs root to send packets
with a wrong address, as an attacker would.
"""
import asyncio
import errno
import json
import random
import socket
import struct
import subprocess
import sys
import time

CABLE_PHONE, CABLE_LAPTOP = "10.213.77.1", "10.213.77.2"
OPEN, LOGIN, DHCP = 9999, 23, 67
ETH_P_IP = 0x0800


def ip(*args):
    return json.loads(subprocess.run(["ip", "-j", *args], check=True, capture_output=True).stdout)


def checksum(data):
    total = sum(struct.unpack(f"!{len(data) // 2}H", data))
    while total >> 16:
        total = (total & 0xFFFF) + (total >> 16)
    return ~total & 0xFFFF


def request(source, target, port, my_port, seq):
    """The IP packet that asks for a connection."""
    a, b = socket.inet_aton(source), socket.inet_aton(target)
    tcp = struct.pack("!HHIIBBHHH", my_port, port, seq, 0, 5 << 4, 2, 1024, 0, 0)
    tcp = tcp[:16] + struct.pack("!H", checksum(a + b + struct.pack("!HH", 6, 20) + tcp)) + tcp[18:]
    head = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 40, seq & 0xFFFF, 0, 64, 6, 0, a, b)
    return head[:10] + struct.pack("!H", checksum(head)) + head[12:] + tcp


def answer(links, wifi, mac, source, target, port):
    """Ask through the Wi-Fi, whatever the addresses. What comes back, on either network?"""
    my_port, seq = random.randrange(20000, 30000), random.getrandbits(32)
    for _ in range(3):
        links[wifi].sendto(request(source, target, port, my_port, seq),
                           (wifi, ETH_P_IP, 0, 0, mac))
        end = time.monotonic() + 1
        while time.monotonic() < end:
            for name, link in links.items():
                try:
                    data = link.recv(2048)
                except BlockingIOError:
                    continue
                start = (data[0] & 15) * 4 if data else 0
                if len(data) < start + 20 or data[9] != 6:
                    continue
                theirs, ours, _, ack, _, flags = struct.unpack("!HHIIBB", data[start:start + 14])
                if (theirs, ours, ack) == (port, my_port, (seq + 1) & 0xFFFFFFFF):
                    return ("open" if flags & 2 else "closed") + f", by {'Wi-Fi' if name == wifi else 'cable'}"
            time.sleep(0.005)
    return "no answer"


async def open_ports(address):
    found, silent, limit = [], [], asyncio.Semaphore(300)

    async def look(port):
        async with limit:
            for _ in range(3):
                try:
                    _, writer = await asyncio.wait_for(asyncio.open_connection(address, port), 3)
                    writer.close()
                    return found.append(port)
                except (TimeoutError, asyncio.TimeoutError):
                    continue
                except OSError as error:
                    if error.errno == errno.ECONNREFUSED:
                        return
            silent.append(port)

    await asyncio.gather(*map(look, range(1, 65536)))
    return sorted(found), len(silent)


def udp_state(address, port):
    """A port where nothing listens is refused at once. One more try each second, as a packet can get
    lost and Linux refuses only about once a second."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        probe.settimeout(1.5)
        probe.connect((address, port))
        for _ in range(5):
            try:
                probe.send(b"?")
                probe.recv(1)
                return "answers"
            except ConnectionRefusedError:
                return "refused"
            except TimeoutError:
                pass
    return "silent"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    address = socket.inet_ntoa(socket.inet_aton(sys.argv[1]))
    route, cable = ip("route", "get", address)[0], ip("route", "get", CABLE_PHONE)[0]
    wifi = route["dev"]
    if "gateway" in route or wifi == cable["dev"]:
        sys.exit("that address isn't in the laptop's own Wi-Fi")
    if "gateway" in cable or cable["prefsrc"] != CABLE_LAPTOP:
        sys.exit("the cable's network is not up")

    good = True

    def check(what, result, wanted):
        nonlocal good
        good &= result == wanted
        print(f"{'ok  ' if result == wanted else 'BAD '} {what}: {result}", flush=True)

    with socket.socket() as probe:
        probe.settimeout(5)
        check(f"port {OPEN} on the Wi-Fi address", "open" if not probe.connect_ex((address, OPEN))
              else "closed", "open")
    with socket.socket() as probe:
        probe.settimeout(5)
        check("the login, over the cable", "open" if not probe.connect_ex((CABLE_PHONE, LOGIN))
              else "closed", "open")
    if not good:
        sys.exit("so the rest would prove nothing. Is the server running? Some routers keep "
                 "Wi-Fi devices apart.")

    neighbour = [n for n in ip("neigh", "show", address, "dev", wifi) if "lladdr" in n]
    mac = bytes.fromhex(neighbour[0]["lladdr"].replace(":", ""))
    links = {}
    for name in (wifi, cable["dev"]):
        links[name] = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(ETH_P_IP))
        links[name].bind((name, ETH_P_IP))
        links[name].setblocking(False)

    me = route["prefsrc"]
    check("a packet made by hand arrives", answer(links, wifi, mac, me, address, OPEN),
          "open, by Wi-Fi")
    check("but not with the cable's sender", answer(links, wifi, mac, CABLE_LAPTOP, address, OPEN),
          "no answer")
    for port, what in (LOGIN, "the login"), (OPEN, "the server"):
        for sender, who in (me, "own sender"), (CABLE_LAPTOP, "the cable's sender"):
            check(f"{what} at the cable's address, through the Wi-Fi, {who}",
                  answer(links, wifi, mac, sender, CABLE_PHONE, port), "no answer")

    check("the cable's address server (UDP 67), on the Wi-Fi address", udp_state(address, DHCP), "refused")
    found, silent = asyncio.run(open_ports(address))
    check("open ports of all 65535 on the Wi-Fi address", found, [OPEN])
    check("ports that didn't answer", silent, 0)
    print("OK: nothing but the test's own server can be reached" if good else "FAILED")
    sys.exit(not good)


if __name__ == "__main__":
    main()
