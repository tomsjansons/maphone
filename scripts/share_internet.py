#!/usr/bin/env python3
"""Let the phone use the laptop's internet over the USB cable, without root on the laptop.

Usage: scripts/share_internet.py          until Ctrl+C
       scripts/share_internet.py --test   throw random input at the part that reads requests

Then on the phone, for programs like apk and wget:

    export http_proxy=http://10.213.77.2:3128 https_proxy=http://10.213.77.2:3128

A small web proxy. It listens only on the laptop's end of the cable and serves only the phone.
For everything else, such as ping, see "Internet for the phone" in docs/device.md.
"""
import asyncio
import random
import re
import sys
from contextlib import suppress

LAPTOP, PHONE, PORT = "10.213.77.2", "10.213.77.1", 3128
LONGEST = 65536  # of a request without what it carries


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
    return (host.decode(), port, first) if 0 < port < 65536 else None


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
            source, there = await asyncio.wait_for(asyncio.open_connection(host, port), 30)
        except OSError:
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


def test(rng=random.Random()):
    assert understand(b"CONNECT a.b:443 HTTP/1.1\r\n\r\n") == ("a.b", 443, None)
    assert understand(b"GET http://a/x?y HTTP/1.1\r\nHost: a\r\nProxy-Connection: keep-alive\r\n\r\n") == (
        "a", 80, b"GET /x?y HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n")
    parts = [b"GET", b"CONNECT", b" ", b"http://", b"a.b", b":", b"443", b"0", b"99999", b"/", b"\r\n", b"\n", b"\0", b" HTTP/1.1", b"Host: a", b"\xff"]
    for _ in range(300_000):
        head = b"".join(rng.choices(parts, k=rng.randrange(12))) + b"\r\n\r\n"
        if wanted := understand(head):
            host, port, first = wanted
            assert re.fullmatch(r"[A-Za-z0-9.-]+", host) and 0 < port < 65536, head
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
