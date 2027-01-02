#!/usr/bin/env python3
"""Hash everything on the phone's storage but userdata, to prove that nothing else changed.

Usage: tools/venv/bin/python scripts/hash_storage.py NAME [OTHER]

Our kernel must be running on the phone. Reads all of it twice, past the phone's memory, and
saves the hashes as build/hashes/NAME.json. Then compares them with the backup, if it is there,
and with the run OTHER. The preloaders can't be read this way, see docs/device.md.
The hashes stay out of the repository: some belong to data that identifies the phone.
"""
import base64
import hashlib
import json
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HASHES = ROOT / "build/hashes"
BACKUP = ROOT / "backup/a30/full"
DISK, CARD = "/dev/mmcblk0", 30535680
SKIP = {"userdata"}
NAMES = ("proinfo nvram protect1 protect2 seccfg lk boot recovery para logo odmdtbo expdb vendor frp tee1 tee2 "
         "nvdata metadata oemkeystore secro keystore system cache userdata sdrpmb flashinfo").split()
SYSTEM = str(NAMES.index("system") + 1)
# Irreplaceable, or the phone doesn't start without it
PRECIOUS = {"proinfo", "nvram", "protect1", "protect2", "seccfg", "lk", "nvdata", "first 34 sectors",
            "last 1024 sectors"}
# What is known to differ from the backup: our system, the note that starts it, and see docs/device.md
CHANGED = {"recovery": "ours", "para": "our note to the bootloader", "system": "known difference",
           "expdb": "the bootloader writes here after a crash"}


def phone(command, tries=3):
    for left in reversed(range(tries)):
        done = subprocess.run([sys.executable, ROOT / "scripts/run_on_phone.py", command], capture_output=True, text=True)
        if done.returncode == 0:
            return done.stdout
        if left:
            time.sleep(2)
    sys.exit(f"the phone: {command}: {done.stdout}{done.stderr}")


def check_battery(least):
    """Hashing is work for all cores: with a nearly empty battery it drains faster than it charges."""
    volts = int(phone("cat /sys/class/power_supply/battery/voltage_now")) / 1e6
    if volts < least:
        sys.exit(f"the battery is at {volts:.2f} V, charge it first")


def sectors(first, count):
    """Read past the phone's memory, so that it is what the chip holds now."""
    text = phone(f"dd if={DISK} bs=512 skip={first} count={count} iflag=direct 2>/dev/null | base64")
    data = base64.b64decode(text)
    if len(data) != count * 512:
        sys.exit(f"sector {first}: got {len(data)} bytes")
    return data


def check_tables():
    """The two copies of the partition table must say the same. Returns the last 1024 sectors."""
    # On the phone the second list is at the start of the last 1024 sectors, not next to its header
    first, second = sectors(0, 34), b"".join(sectors(at, 128) for at in range(CARD - 1024, CARD, 128))
    entries = first[1024:1024 + 26 * 128]
    a, b = first[512:604], second[-512:][:92]
    for header, own, other, data, start in ((a, 1, CARD - 1, first, 0), (b, CARD - 1, 1, second, CARD - 1024)):
        assert header[:8] == b"EFI PART", "no partition table"
        crc, = struct.unpack_from("<I", header, 16)
        assert zlib.crc32(header[:16] + bytes(4) + header[20:]) == crc, "wrong checksum of a header"
        mine, theirs = struct.unpack_from("<QQ", header, 24)
        where, count, size, crc = struct.unpack_from("<QIII", header, 72)
        assert (mine, theirs, count, size) == (own, other, 26, 128) and start <= where < CARD - 1, \
            f"a header says something else: {mine} {theirs} {where} {count} {size}"
        listed = data[(where - start) * 512:][:len(entries)]
        assert zlib.crc32(listed) == crc, "wrong checksum of the entries"
        assert listed == entries, "the two copies list different partitions"
    assert a[40:72] == b[40:72], "the two copies differ in limits or the disk's ID"
    saved = BACKUP / "gpt.bin"
    if saved.exists():
        assert first.startswith(saved.read_bytes()), "the first copy is not as in the backup"
    return second


def read_all():
    numbers = {str(n): name for n, name in enumerate(NAMES, 1) if name not in SKIP}
    numbers |= {"first": "first 34 sectors", "last": "last 1024 sectors"}
    # In the background, as run_on_phone.py waits for 20 seconds only. In short lines: the
    # phone's shell takes no more than 1000 letters at once.
    phone("h() { echo $(dd if=$1 iflag=direct $3 2>/dev/null | sha256sum) $2; }; rm -f /tmp/hashes; "
          # "system" is as large as all others together, and a core hashes only 10 MB a second
          f"({f'h {DISK}p{SYSTEM} {SYSTEM} bs=1M & ' if SYSTEM in numbers else ''}"
          f"for n in {' '.join(n for n in numbers if n.isdigit() and n != SYSTEM)}; do h {DISK}p$n $n bs=1M; done; "
          f"h {DISK} first 'bs={34 * 512} count=1'; h {DISK} last 'bs=512k skip={(CARD - 1024) // 1024}'; "
          "wait; echo done) >/tmp/hashes 2>&1 &")
    while True:
        time.sleep(5)
        check_battery(3.7)
        out = phone("cat /tmp/hashes")
        if out.rstrip().endswith("done"):
            break
    found = {}
    for line in out.splitlines()[:-1]:
        digest, _, number = line.split()
        found[numbers[number]] = digest
    nothing = hashlib.sha256().hexdigest()
    missing = [name for name in numbers.values() if found.get(name, nothing) == nothing]
    if missing:
        sys.exit(f"could not read {missing}")
    return found


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    HASHES.mkdir(parents=True, exist_ok=True)
    target = HASHES / f"{sys.argv[1]}.json"
    if target.exists():
        sys.exit(f"{target} is there already")
    started = time.monotonic()
    check_battery(3.8)
    second = check_tables()
    (HASHES / f"{sys.argv[1]}-gpt_second.bin").write_bytes(second)
    print("both partition tables are intact and say the same")
    one, two = read_all(), read_all()
    print(f"read twice in {time.monotonic() - started:.0f} s")
    bad = [name for name in one if one[name] != two[name]]
    for name in bad:
        print(f"FAIL {name}: two reads differ")
    target.write_text(json.dumps(one, indent=1))
    for name, digest in one.items():
        saved = BACKUP / f"{name}.bin"
        if saved.exists():
            newer = BACKUP.parent / "2027-01-02" / saved.name  # five of them changed, see docs/backup.md
            same = digest in [hashlib.sha256(f.read_bytes()).hexdigest() for f in (saved, newer) if f.exists()]
        else:
            print(f"     {name}: not in the backup")
            continue
        if same:
            print(f"OK   {name}: as in the backup")
        elif name in CHANGED:
            print(f"     {name}: not as in the backup ({CHANGED[name]})")
        else:
            print(f"FAIL {name}: not as in the backup")
            bad.append(name)
    if len(sys.argv) == 3:
        before = json.loads((HASHES / f"{sys.argv[2]}.json").read_text())
        for name in sorted(before.keys() | one.keys()):
            if before.get(name) != one.get(name):
                fine = name in ("expdb", "recovery")  # the bootloader's, and where our images go
                print(f"{'NOTE' if fine else 'FAIL'} {name}: changed since {sys.argv[2]}")
                if not fine:
                    bad.append(name)
        print(f"compared with {sys.argv[2]}")
    precious = [name for name in bad if name in PRECIOUS]
    print(f"STOP: {', '.join(sorted(set(bad)))}{' -- PRECIOUS' if precious else ''}" if bad else "OK: all as it should be")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
