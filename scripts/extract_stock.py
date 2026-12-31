#!/usr/bin/env python3
"""Take the stock kernel and its device tree out of the backup.

Usage: extract_stock.py

Reads backup/a30/critical/recovery.bin and writes:
  build/stock/vmlinux.raw   the kernel, uncompressed, for extract_touch.py
  build/stock/boot/dt.dtb   the device tree the bootloader insists on finding

The stock kernel is a zImage: a small unpacker, the kernel as gzip, and the
device tree at the very end. `boot` holds the same kernel as `recovery`.
"""
import struct
import sys
import zlib

sys.dont_write_bytecode = True
import build_image as b

GZIP, DTB = b"\x1f\x8b\x08", b"\xd0\x0d\xfe\xed"


def main():
    if sys.argv[1:]:
        sys.exit(__doc__)
    _, kernel, _ = b.unpack((b.BACKUP / "recovery.bin").read_bytes())
    vmlinux = zlib.decompressobj(31).decompress(kernel[kernel.index(GZIP):])
    dtb = kernel[kernel.rindex(DTB):]
    if struct.unpack_from(">I", dtb, 4)[0] != len(dtb):
        sys.exit("the kernel does not end with a device tree")
    for name, data in (("vmlinux.raw", vmlinux), ("boot/dt.dtb", dtb)):
        path = b.BUILD / "stock" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        print(f"{path.relative_to(b.ROOT)}: {len(data)} bytes")


if __name__ == "__main__":
    main()
