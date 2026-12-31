#!/usr/bin/env python3
"""Build build/maphone-recovery.img: the stock kernel plus our RAM disk.

Usage: build_image.py            build the image
       build_image.py --check    prove the packer reproduces the stock images

Only reads the backup and writes to build/. It never talks to the phone.
"""
import gzip
import hashlib
import io
import stat
import struct
import sys
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BACKUP = ROOT / "backup/a30/critical"
BUILD = ROOT / "build"
PARTITION_SIZE = 16 << 20

# Static BusyBox for ARMv7, checked against Alpine's signed index with apk.
BUSYBOX_APK = "busybox-static-1.37.0-r34.apk"
BUSYBOX_URL = f"https://dl-cdn.alpinelinux.org/alpine/v3.23/main/armv7/{BUSYBOX_APK}"
BUSYBOX_SHA256 = "672d562d453600870dd4ca14b6f212287cca2432110eea881688b70e5ddcf121"

# Android boot image header, version 0. The two gaps are the kernel address
# fields and the command line, which we keep from the stock image.
KERNEL_SIZE, RAMDISK_SIZE, SECOND_SIZE, PAGE_SIZE = 8, 16, 24, 36
ID_OFFSET = 576


def u32(data, offset):
    return struct.unpack_from("<I", data, offset)[0]


def pad(data, page):
    return data + bytes(-len(data) % page)


def unpack(image):
    """Return (header page, kernel, ramdisk)."""
    if image[:8] != b"ANDROID!" or u32(image, SECOND_SIZE):
        sys.exit("not the kind of boot image this script handles")
    page = u32(image, PAGE_SIZE)
    ksize, rsize = u32(image, KERNEL_SIZE), u32(image, RAMDISK_SIZE)
    ramdisk_at = page + ksize + (-ksize % page)
    return image[:page], image[page:page + ksize], image[ramdisk_at:ramdisk_at + rsize]


def pack(header, kernel, ramdisk):
    header = bytearray(header)
    page = u32(header, PAGE_SIZE)
    struct.pack_into("<I", header, KERNEL_SIZE, len(kernel))
    struct.pack_into("<I", header, RAMDISK_SIZE, len(ramdisk))
    digest = hashlib.sha1()
    for part in (kernel, ramdisk, b""):
        digest.update(part + struct.pack("<I", len(part)))
    header[ID_OFFSET:ID_OFFSET + 32] = digest.digest().ljust(32, b"\0")
    return bytes(header) + pad(kernel, page) + pad(ramdisk, page)


def fetch_busybox():
    apk = BUILD / BUSYBOX_APK
    if not apk.exists():
        print(f"downloading {BUSYBOX_URL}")
        with urllib.request.urlopen(BUSYBOX_URL, timeout=60) as r:
            apk.write_bytes(r.read())
    data = apk.read_bytes()
    if hashlib.sha256(data).hexdigest() != BUSYBOX_SHA256:
        sys.exit(f"{apk} has the wrong hash, delete it and try again")
    with tarfile.open(fileobj=io.BytesIO(gzip.decompress(data)), ignore_zeros=True) as tar:
        return tar.extractfile("bin/busybox.static").read()


def cpio(entries):
    """Make a newc archive. Written by hand so device nodes don't need root."""
    out = bytearray()
    for ino, (name, mode, rdev, data) in enumerate([*entries, ("TRAILER!!!", 0, (0, 0), b"")], 1):
        raw = name.encode() + b"\0"
        fields = (ino, mode, 0, 0, 1, 0, len(data), 0, 0, *rdev, len(raw), 0)
        out += b"070701" + "".join(f"{f:08X}" for f in fields).encode() + raw
        out += bytes(-len(out) % 4) + data
        out += bytes(-len(out) % 4)
    return bytes(out)


def build_ramdisk():
    directory, program, plain = stat.S_IFDIR | 0o755, stat.S_IFREG | 0o755, stat.S_IFREG | 0o644
    entries = [(d, directory, (0, 0), b"") for d in ("bin", "dev", "etc", "proc", "sys")]
    # The kernel opens /dev/console for /init before anything can create it.
    entries += [("dev/console", stat.S_IFCHR | 0o600, (5, 1), b""),
                ("dev/null", stat.S_IFCHR | 0o666, (1, 3), b""),
                ("dev/kmsg", stat.S_IFCHR | 0o600, (1, 11), b""),
                ("bin/busybox", program, (0, 0), fetch_busybox())]
    source = ROOT / "rootfs"
    for path in sorted(p for p in source.rglob("*") if p.is_file()):
        name = str(path.relative_to(source))
        entries.append((name, program if name == "init" else plain, (0, 0), path.read_bytes()))
    tap = BUILD / "tap"  # from src/tap.c; init starts it if it is there
    if tap.exists():
        entries.append(("bin/tap", program, (0, 0), tap.read_bytes()))
    return gzip.compress(cpio(entries), 9, mtime=0)


def main():
    if sys.argv[1:] == ["--check"]:
        for name in ("boot", "recovery"):
            stock = (BACKUP / f"{name}.bin").read_bytes()
            packed = pack(*unpack(stock))
            if stock[:len(packed)] != packed:
                sys.exit(f"{name}: repacked image differs from stock")
            print(f"{name}: repacked image is identical up to the {len(packed):#x} byte signature offset")
        return
    if sys.argv[1:]:
        sys.exit(__doc__)
    BUILD.mkdir(exist_ok=True)
    header, kernel, _ = unpack((BACKUP / "recovery.bin").read_bytes())
    ramdisk = build_ramdisk()
    image = pack(header, kernel, ramdisk)
    if len(image) > PARTITION_SIZE:
        sys.exit("image is larger than the recovery partition")
    (BUILD / "maphone-ramdisk.cpio.gz").write_bytes(ramdisk)
    out = BUILD / "maphone-recovery.img"
    out.write_bytes(image)
    print(f"{out.relative_to(ROOT)}: {len(image) / 2**20:.1f} MB of 16, RAM disk {len(ramdisk) / 1024:.0f} KB")
    print(f"sha256 {hashlib.sha256(image).hexdigest()}")


if __name__ == "__main__":
    main()
