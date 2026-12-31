#!/usr/bin/env python3
"""Take the touch controller's firmware out of the phone's own stock kernel.

Usage: extract_touch.py build/stock/vmlinux.raw OUTDIR

Writes OUTDIR/silead/gsl968-{a,b}.fw and gsl968-{a,b}.map. The files are
not ours to publish, so keep OUTDIR out of git.

.fw   what the silead driver uploads: pairs of 32-bit numbers, register and
      value. Register 0xf0 picks a page, each page has 32 values.
.map  sensor position to screen pixel: the two table lengths, then a pixel for
      each position along the chip's X axis, then for its Y axis. All 16-bit.
"""
import hashlib
import struct
import sys
from pathlib import Path

BASE = 0xC0008000          # address the kernel file is loaded at
CFG_TABLE = 0xC0B8C3F4     # gsl_cfg_table, from the code of gsl_sw_init()
STOCK_SHA256 = "a9b4d31d5de268079b6e07ba1fe95326893d71ff1314d7e4e64828f435d058a7"


def words(raw, address, count):
    return struct.unpack_from(f"<{count}I", raw, address - BASE)


def firmware(raw, address, records):
    """Cut out one firmware, checking that it looks like one."""
    data = words(raw, address, records * 2)
    pairs = list(zip(data[::2], data[1::2]))
    pages = [pairs[i:i + 33] for i in range(0, records, 33)]
    for page in pages:
        assert [offset for offset, _ in page] == [0xF0, *range(0, 0x80, 4)]
    numbers = [page[0][1] for page in pages]
    assert len(set(numbers)) == len(numbers) and max(numbers) < 0x100
    return struct.pack(f"<{records * 2}I", *data)


def signed(half):
    return half - 0x10000 if half & 0x8000 else half


def quotient(a, b):
    """Divide like C does."""
    return -(-a // b) if a < 0 else a // b


def stretch(position, ranges, size):
    """Pull positions near an edge towards it, as fingers can't reach it."""
    pulled = 0
    for reach, strength in ranges:
        if not reach:
            break
        if position < reach:
            pulled += (reach - position) * strength // 128
            position = reach
    return min(max(position - pulled, 1), size - 1)


def axis_table(conf, axis):
    """The stock driver's arithmetic (gsl_alg_id_main) for one axis."""
    low = axis == "x"
    pick = (lambda word: word & 0xFFFF) if low else (lambda word: word >> 16)
    lines, pixels = pick(conf[0x13]), pick(conf[0x14])
    size = lines * 64
    scale, shift = (signed(half) for half in divmod(conf[0x24 if low else 0x23], 0x10000))
    within = struct.pack("<16I", *conf[0x109 if low else 0x119:][:16])
    correct = conf[0x100]
    assert correct == 0x221 and not any(conf[0x101:0x109])   # one table for all lines
    assert not any(conf[0x25:0x28]) and conf[0x1A] == 0      # no cut-off edges or corners
    assert not conf[0x10] & 0b1110                           # not mirrored or swapped
    pairs = [(word & 0xFFFF, word >> 16) for word in conf[0x2A:0x3A]]
    near, far = (pairs[0:4], pairs[4:8]) if low else (pairs[8:12], pairs[12:16])
    assert all(reach <= 270 for reach, _ in near + far)      # else they are pixels
    table = []
    for position in range(size):
        if 64 <= position <= size - 64:
            position = position & ~63 | within[position & 63] & 63
        if any(conf[0x2A:0x3A]):
            position = stretch(position, near, size)
            position = size - stretch(size - position, far, size)
        position = quotient((position - shift) * scale + 2048, 4096)
        table.append(min(max(quotient(position * pixels, size), 1), pixels - 1))
    return table


def main():
    raw = Path(sys.argv[1]).read_bytes()
    out = Path(sys.argv[2]) / "silead"
    if hashlib.sha256(raw).hexdigest() != STOCK_SHA256:
        sys.exit("This is not the stock kernel the addresses were found in.")
    out.mkdir(parents=True, exist_ok=True)
    table = [words(raw, CFG_TABLE + 16 * i, 4) for i in range(3)]
    assert table[0][1] != table[1][1] and all(                # the third repeats the second
        words(raw, table[1][i], n) == words(raw, table[2][i], n)
        for i, n in ((0, 2 * table[1][1]), (2, table[1][3])))
    for name, (address, records, conf_address, length) in zip("ab", table):
        code = firmware(raw, address, records)
        conf = words(raw, conf_address, length)
        x, y = axis_table(conf, "x"), axis_table(conf, "y")
        (out / f"gsl968-{name}.map").write_bytes(
            struct.pack(f"<{2 + len(x) + len(y)}H", len(x), len(y), *x, *y))
        print(f"gsl968-{name}.map: {len(x)} x {len(y)} positions, "
              f"up to pixel {max(x)} x {max(y)}")
        (out / f"gsl968-{name}.fw").write_bytes(code)
        page3 = code.index(struct.pack("<II", 0xF0, 3))
        print(f"gsl968-{name}.fw: {len(code)} bytes, {len(code) // 264} pages, "
              f"version {struct.unpack_from('<I', code, page3 + 12)[0]:08x}")


if __name__ == "__main__":
    main()
