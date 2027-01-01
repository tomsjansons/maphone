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

# Programs for ARMv7 from Alpine: package, its hash (checked against Alpine's signed index
# with apk), file in it, name on the phone. The first is static. The DHCP server and
# telnetd come only in the second, which needs the C library.
ALPINE_URL = "https://dl-cdn.alpinelinux.org/alpine/v3.23/main/armv7/"
ALPINE = (
    ("busybox-static-1.37.0-r34.apk", "672d562d453600870dd4ca14b6f212287cca2432110eea881688b70e5ddcf121",
     "bin/busybox.static", "bin/busybox"),
    ("busybox-extras-1.37.0-r34.apk", "0f134bdb5b27c62ccb85043ef3f4b893758f54adba6dc6454adf3bab5d4dedc0",
     "bin/busybox-extras", "bin/busybox-extras"),
    ("musl-1.2.5-r25.apk", "375fd36c05dc16e3c90f0446a405659a8a5e0156c999abd670a2b328c175eef6",
     "lib/ld-musl-armhf.so.1", "lib/ld-musl-armhf.so.1"),
)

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


def fetch(package, sha256, member):
    """Return one file from an Alpine package, downloading it once."""
    apk = BUILD / package
    if not apk.exists():
        print(f"downloading {ALPINE_URL}{package}")
        with urllib.request.urlopen(ALPINE_URL + package, timeout=60) as r:
            apk.write_bytes(r.read())
    data = apk.read_bytes()
    if hashlib.sha256(data).hexdigest() != sha256:
        sys.exit(f"{apk} has the wrong hash, delete it and try again")
    with tarfile.open(fileobj=io.BytesIO(gzip.decompress(data)), ignore_zeros=True) as tar:
        return tar.extractfile(member).read()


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
    entries = [(d, directory, (0, 0), b"") for d in ("bin", "dev", "etc", "lib", "proc", "sys")]
    # The kernel opens /dev/console for /init before anything can create it.
    entries += [("dev/console", stat.S_IFCHR | 0o600, (5, 1), b""),
                ("dev/null", stat.S_IFCHR | 0o666, (1, 3), b""),
                ("dev/kmsg", stat.S_IFCHR | 0o600, (1, 11), b"")]
    entries += [(name, program, (0, 0), fetch(package, sha256, member))
                for package, sha256, member, name in ALPINE]
    source = ROOT / "rootfs"
    for path in sorted(p for p in source.rglob("*") if p.is_file()):
        name = str(path.relative_to(source))
        mode = program if name == "init" or name.startswith("bin/") else plain
        entries.append((name, mode, (0, 0), path.read_bytes()))
    for name in ("tap", "usb_login", "sound"):  # from src/; init starts the first two
        if (BUILD / name).exists():
            entries.append((f"bin/{name}", program, (0, 0), (BUILD / name).read_bytes()))
    # Radio firmware and this phone's calibration, from extract_wifi.py
    firmware = BUILD / "wifi-firmware"
    paths = sorted(firmware.rglob("*"))
    if paths:
        print("with the radio firmware and this phone's calibration: don't share these images")
        entries.append(("lib/firmware", directory, (0, 0), b""))
    entries += [(f"lib/firmware/{p.relative_to(firmware)}", *((directory, (0, 0), b"") if p.is_dir() else
                 (stat.S_IFREG | 0o600, (0, 0), p.read_bytes()))) for p in paths]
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
