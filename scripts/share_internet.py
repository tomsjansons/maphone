#!/usr/bin/env python3
"""Let the phone use the laptop's internet over the USB cable, without root on the laptop.

Usage: scripts/share_internet.py          until Ctrl+C
       scripts/share_internet.py --test   throw random input at the part that reads requests

Then on the phone, for programs like apk and wget:

    export http_proxy=http://10.213.77.2:3128 https_proxy=http://10.213.77.2:3128

A small web proxy. It listens only on the laptop's end of the cable and serves only the phone,
and it only goes to web servers on the public internet: not to the laptop itself, nor to its network.
For everything else, such as ping, see "Internet for the phone" in docs/device.md.
"""
import asyncio
import ipaddress
import random
import re
import socket
import sys
from contextlib import suppress

LAPTOP, PHONE, PORT = "10.213.77.2", "10.213.77.1", 3128
LONGEST = 65536  # of a request without what it carries
PORTS = (80, 443)
PUBLIC_6 = ipaddress.ip_network("2000::/3")
TRANSLATED = [ipaddress.ip_network(net) for net in ("2001::/32", "2002::/16")]  # Teredo, 6to4


def understand(head):
    """What a request wants: (host, port, what to send there first), or None. Nothing but thinking."""
    line, _, rest = head.partition(b"\r\n")
    if m := re.fullmatch(rb"CONNECT ([A-Za-z0-9.-]{1,253}):(\d{1,5}) HTTP/1\.[01]", line):
        host, port, first = m[1], int(m[2]), None
    elif m := re.fullmatch(rb"(GET|HEAD) http://([A-Za-z0-9.-]{1,253})(?::(\d{1,5}))?(/[!-~]*)? HTTP/1\.[01]", line):
        host, port = m[2], int(m[3] or 80)
        # One request per connection, so what follows never belongs to another server
        fields = [f for f in rest.split(b"\r\n") if f and not re.match(rb"(?i)(proxy-)?connection\s*:", f)]
        first = b"\r\n".join([m[1] + b" " + (m[4] or b"/") + b" HTTP/1.1", *fields, b"Connection: close", b"", b""])
    else:
        return None
    return (host.decode(), port, first) if port in PORTS else None


def allowed(address, source):
    """Whether ADDRESS is on the public internet. SOURCE is the laptop's own address for going there.
    Nothing but thinking."""
    try:
        there, here = ipaddress.ip_address(address), ipaddress.ip_address(source)
    except ValueError:
        return False
    if there.version == 6:
        # IPv4 in another form: a translator may bring it to our own network. Nobody needs these.
        if there.scope_id or there not in PUBLIC_6 or any(there in net for net in TRANSLATED):
            return False
        # Here everything has a public address, also the laptop and its neighbours
        if here.version == 6 and int(there) >> 64 == int(here) >> 64:
            return False
    return there.is_global and not there.is_multicast and there != here


async def addresses(host, port):
    """Those of HOST that are allowed"""
    for family, *_, where in await asyncio.get_running_loop().getaddrinfo(host, port, type=socket.SOCK_STREAM):
        with suppress(OSError), socket.socket(family, socket.SOCK_DGRAM) as probe:
            probe.connect(where)  # sends nothing, only picks the way
            if allowed(where[0], probe.getsockname()[0]):
                yield where[0]


async def connect(host, port):
    """Goes to the very address that was checked: asking for the name again could give another one."""
    problem = PermissionError("not on the public internet")
    async for address in addresses(host, port):
        try:
            return await asyncio.wait_for(asyncio.open_connection(address, port), 15)
        except (OSError, asyncio.TimeoutError) as error:
            problem = error
    raise problem


async def copy(reader, writer):
    with suppress(OSError):
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
        writer.write_eof()


async def serve(reader, writer):
    there = None
    try:
        if writer.get_extra_info("peername")[0] != PHONE:
            return
        wanted = understand((await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), 30)))
        if not wanted:
            writer.write(b"HTTP/1.1 400 Bad Request\r\n\r\n")
            return
        host, port, first = wanted
        print(f"{host}:{port}", flush=True)
        try:
            source, there = await connect(host, port)
        except PermissionError as error:
            print(f"{host}: refused, {error}", flush=True)
            writer.write(b"HTTP/1.1 403 Forbidden\r\n\r\n")
            return
        except (OSError, asyncio.TimeoutError):
            writer.write(b"HTTP/1.1 502 Bad Gateway\r\n\r\n")
            return
        if first is None:
            writer.write(b"HTTP/1.1 200 OK\r\n\r\n")
        else:
            there.write(first)
        await asyncio.gather(copy(reader, there), copy(source, writer))
    except (OSError, asyncio.IncompleteReadError, asyncio.LimitOverrunError, asyncio.TimeoutError):
        pass
    finally:
        for end in (writer, there):
            if end:
                end.close()


def test_allowed(rng):
    here4, here6 = "192.168.1.5", "2a00:1450:4001:82a::5"
    for good in ("151.101.2.132", "1.1.1.1", "2606:4700::1111", "2a04:4e42::644", "2a00:1450:4001:82b::5"):
        assert allowed(good, here6 if ":" in good else here4), good
    for bad in ("127.0.0.1", "127.9.9.9", "0.0.0.0", "10.213.77.1", "10.213.77.2", "192.168.1.1", "172.16.0.1", "172.31.255.255",
                "169.254.1.1", "100.64.0.1", "192.0.2.1", "198.18.0.1", "224.0.0.1", "239.1.1.1", "240.0.0.1", "255.255.255.255",
                "::", "::1", "fe80::1", "fe80::1%eth0", "fc00::1", "fd12::1", "ff02::1", "2001:db8::1", "::ffff:127.0.0.1",
                "::ffff:192.168.1.1", "::ffff:1.1.1.1", "::127.0.0.1", "64:ff9b::7f00:1", "64:ff9b:1::1", "2002:7f00:1::1",
                "2001::1", here6, "2a00:1450:4001:82a::1", "localhost", "", "1.1.1", "1.1.1.1 "):
        assert not allowed(bad, here6 if ":" in bad else here4), bad
    assert not allowed("151.101.2.132", "151.101.2.132")  # the laptop itself, if it has a public address
    private = [ipaddress.ip_network(net) for net in ("0.0.0.0/8", "10.0.0.0/8", "127.0.0.0/8", "169.254.0.0/16", "172.16.0.0/12",
                                                     "192.168.0.0/16", "100.64.0.0/10", "224.0.0.0/3")]
    for _ in range(100_000):
        net = rng.choice(private)
        inside = net[rng.randrange(net.num_addresses)]
        assert not allowed(str(inside), here4), inside
        assert not allowed(f"::ffff:{inside}", here6) and not allowed(str(ipaddress.ip_address(0x64ff9b << 96 | int(inside))), here6), inside
        other = ipaddress.ip_address(rng.getrandbits(128))
        assert not allowed(str(other), here6) or int(other) >> 125 == 1, other


def test(rng=random.Random()):
    assert understand(b"CONNECT a.b:443 HTTP/1.1\r\n\r\n") == ("a.b", 443, None)
    assert understand(b"GET http://a/x?y HTTP/1.1\r\nHost: a\r\nProxy-Connection: keep-alive\r\n\r\n") == (
        "a", 80, b"GET /x?y HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n")
    for head in (b"CONNECT a.b:22", b"CONNECT localhost:5432", b"GET http://a:8080/", b"CONNECT [::1]:443", b"GET http://u@a/"):
        assert understand(head + b" HTTP/1.1\r\n\r\n") is None, head
    test_allowed(rng)
    parts = [b"GET", b"CONNECT", b" ", b"http://", b"a.b", b":", b"443", b"0", b"99999", b"/", b"\r\n", b"\n", b"\0", b" HTTP/1.1", b"Host: a", b"\xff"]
    for _ in range(300_000):
        head = b"".join(rng.choices(parts, k=rng.randrange(12))) + b"\r\n\r\n"
        if wanted := understand(head):
            host, port, first = wanted
            assert re.fullmatch(r"[A-Za-z0-9.-]+", host) and port in PORTS, head
            assert first is None or first.endswith(b"Connection: close\r\n\r\n") and first.count(b"\r\n\r\n") == 1, head
    print("OK")


async def main():
    server = await asyncio.start_server(serve, LAPTOP, PORT, limit=LONGEST)
    print(f"serving the phone on {LAPTOP}:{PORT}", flush=True)
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        test()
    elif sys.argv[1:]:
        sys.exit(__doc__)
    else:
        with suppress(KeyboardInterrupt):
            asyncio.run(main())
