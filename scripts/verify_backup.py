#!/usr/bin/env python3
"""Check a phone backup made with the commands in docs/backup.md.

Usage: verify_backup.py BACKUP_DIR

mtkclient does not check the checksums the phone sends and can exit normally
after a failed read, so this checks the files themselves:
  - every partition except userdata and cache is present with the size the
    partition table gives
  - the critical partitions read the same both times
  - files that start with a known signature do so, and none are blank
Writes SHA256SUMS in BACKUP_DIR if everything passes.
"""
import hashlib
import struct
import sys
from pathlib import Path

SECTOR = 512
SKIPPED = {"userdata", "cache"}
CRITICAL = [
    "boot", "recovery", "lk", "nvram", "nvdata", "protect1", "protect2",
    "proinfo", "seccfg", "preloader_a", "preloader_b",
]
PRELOADERS = ["preloader_a", "preloader_b"]
MAGIC = {"boot": b"ANDROID!", "recovery": b"ANDROID!",
         "preloader_a": (b"EMMC_BOOT", b"MMM\x01")}
# These hold data on any working phone, so a blank file means a bad read.
NOT_BLANK = {"boot", "recovery", "lk", "nvram", "nvdata", "proinfo", "system",
             "vendor", "preloader_a"}


def read_gpt(path):
    """Return {partition name: size in bytes} from a raw dump of the table."""
    data = path.read_bytes()
    header = data[SECTOR:2 * SECTOR]
    if header[:8] != b"EFI PART":
        sys.exit(f"{path}: no partition table found")
    entries_lba, count, size = struct.unpack_from("<QII", header, 72)
    parts = {}
    for i in range(count):
        entry = data[entries_lba * SECTOR + i * size:][:size]
        if len(entry) < 128 or entry[:16] == bytes(16):
            continue
        first, last = struct.unpack_from("<QQ", entry, 32)
        name = entry[56:128].decode("utf-16-le").rstrip("\0")
        parts[name] = (last - first + 1) * SECTOR
    return parts


def scan(path):
    """Return (sha256, blank), where blank means every byte is 00 or every byte is FF."""
    digest = hashlib.sha256()
    zero = ones = True
    with path.open("rb") as f:
        while chunk := f.read(1 << 20):
            digest.update(chunk)
            zero = zero and not chunk.strip(b"\0")
            ones = ones and not chunk.strip(b"\xff")
    return digest.hexdigest(), zero or ones


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    root = Path(sys.argv[1])
    parts = read_gpt(root / "critical/gpt.bin")
    print(f"{len(parts)} partitions in the table")
    problems, sums = [], {}

    wanted = [n for n in parts if n not in SKIPPED] + PRELOADERS
    for missing in [n for n in CRITICAL if n not in wanted]:
        problems.append(f"{missing}: not in the partition table")

    for folder, names in (("critical", CRITICAL), ("full", wanted)):
        for name in names:
            rel = f"{folder}/{name}.bin"
            path = root / rel
            if not path.is_file():
                problems.append(f"{rel}: missing")
                continue
            size = path.stat().st_size
            if size == 0 or (name in parts and size != parts[name]):
                problems.append(f"{rel}: {size} bytes, expected {parts.get(name, 'some')}")
            digest, blank = scan(path)
            sums[rel] = digest
            if blank:
                if name in NOT_BLANK:
                    problems.append(f"{rel}: blank")
                else:
                    print(f"note: {rel} is blank")
            if name in MAGIC:
                with path.open("rb") as f:
                    if not f.read(16).startswith(MAGIC[name]):
                        problems.append(f"{rel}: does not start with {MAGIC[name]!r}")

    for name in CRITICAL:
        first, second = sums.get(f"critical/{name}.bin"), sums.get(f"full/{name}.bin")
        if first and second:
            if first == second:
                print(f"same twice: {name}")
            else:
                problems.append(f"{name}: the two reads differ")

    if problems:
        print("\nPROBLEMS")
        print("\n".join(problems))
        sys.exit(1)
    sums["critical/gpt.bin"] = scan(root / "critical/gpt.bin")[0]
    (root / "SHA256SUMS").write_text(
        "".join(f"{digest}  {rel}\n" for rel, digest in sorted(sums.items())))
    print(f"\nOK: {len(sums)} files checked, SHA256SUMS written")


if __name__ == "__main__":
    main()
