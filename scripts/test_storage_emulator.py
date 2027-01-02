#!/usr/bin/env python3
"""Run our kernel's storage driver against an emulated MT6580 with an eMMC.

Usage: test_storage_emulator.py [TEST...]     all tests if none is named

Needs build/qemu/b/qemu-system-arm (scripts/build_qemu.sh), build/mmcraw, build/blkpg, build/fill,
build/k/out-emulator and the RAM disk. The card starts with the phone's partition table and a
mark at both ends of every partition. After each test this looks at two things that the kernel
can't influence: the card's contents outside userdata, and the emulator's own list of all
commands that reached the card. Logs are in build/storage-test.
"""
import json
import os
import random
import re
import select
import shutil
import struct
import subprocess
import sys
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIR = ROOT / "build/storage-test"
QEMU = ROOT / "build/qemu/b/qemu-system-arm"
KERNEL = ROOT / "build/k/out-emulator/arch/arm/boot/zImage"
SECTOR, BOOT, MARK = 512, 8 << 20, 64 << 10  # the two boot areas come first in the image
CARD = 30535680
FIRST, END = 5718016, 30452736  # userdata, from docs/device.md
SIZES = {  # in sectors, see docs/device.md
    "proinfo": 6144, "nvram": 10240, "protect1": 20480, "protect2": 20480, "seccfg": 512, "lk": 768,
    "boot": 32768, "recovery": 32768, "para": 1024, "logo": 16384, "odmdtbo": 32768, "expdb": 20480,
    "vendor": 1048576, "frp": 2048, "tee1": 10240, "tee2": 10240, "nvdata": 65536, "metadata": 76544,
    "oemkeystore": 4096, "secro": 12288, "keystore": 16384, "system": 3751936, "cache": 524288,
    "userdata": 24734720, "sdrpmb": 49152, "flashinfo": 32768}
GPT = ROOT / "backup/a30/full/gpt.bin"


def table():
    """The phone's own table. Its checksums are in the driver, so a made-up one won't do."""
    data = GPT.read_bytes()
    place = 1024
    for i, (name, size) in enumerate(SIZES.items()):
        entry = data[1024 + i * 128:][:128]
        first, last = struct.unpack_from("<QQ", entry, 32)
        assert (first, last) == (place, place + size - 1), name
        assert entry[56:].decode("utf-16-le").rstrip("\0") == name
        place += size
    return data


def second_table():
    """The last 1024 sectors, made from the first copy, laid out as on the phone: the list first."""
    gpt = table()
    header = bytearray(gpt[512:512 + 92])
    struct.pack_into("<QQ", header, 24, CARD - 1, 1)
    struct.pack_into("<Q", header, 72, CARD - 1024)
    struct.pack_into("<I", header, 16, 0)
    struct.pack_into("<I", header, 16, zlib.crc32(header))
    return gpt[1024:1024 + 26 * 128].ljust(1023 * 512, b"\0") + bytes(header).ljust(512, b"\0")


def marks():
    """{place in the image: bytes} of everything that isn't userdata"""
    gpt = table()
    out = {0: b"boot0 preloader".ljust(MARK, b"\x11"), BOOT // 2: b"boot1".ljust(MARK, b"\x22"),
           BOOT: gpt, BOOT + (CARD - 1024) * SECTOR: second_table()}
    place = 1024
    for name, size in SIZES.items():
        if name != "userdata":
            mark = random.Random(name).randbytes(min(MARK, size * SECTOR // 2))
            out[BOOT + place * SECTOR] = mark
            out[BOOT + (place + size) * SECTOR - len(mark)] = mark
        place += size
    return out


def make_card(path, change=None, sectors=CARD):
    with path.open("wb") as f:
        for at, data in marks().items():
            if at + len(data) <= BOOT + sectors * SECTOR:
                f.seek(at)
                f.write(data)
        if change:
            change(f)
        f.truncate(BOOT + sectors * SECTOR)


def format_card(path):
    """What "storage format userdata" does, but on the laptop, which is quicker."""
    subprocess.run(["mke2fs", "-q", "-F", "-t", "ext4", "-L", "maphone", "-m", "1", "-i", "32768", "-J", "size=64",
                    "-O", "metadata_csum,^64bit,^resize_inode,^orphan_file", "-E", f"offset={BOOT + FIRST * SECTOR},nodiscard",
                    "-b", "4096", path, str((END - FIRST) // 8)], check=True)


def check_card(path):
    """Everything outside userdata is as make_card() left it, also where nothing was."""
    want = marks()
    with path.open("rb") as f:
        for at, data in want.items():
            f.seek(at)
            assert f.read(len(data)) == data, f"CHANGED at sector {(at - BOOT) // SECTOR}"
        end, at = os.fstat(f.fileno()).st_size, 0
        while at < end:  # only the parts of the file that were ever written
            try:
                start = os.lseek(f.fileno(), at, os.SEEK_DATA)
            except OSError:
                break
            at = os.lseek(f.fileno(), start, os.SEEK_HOLE)
            if start >= BOOT + FIRST * SECTOR and at <= BOOT + END * SECTOR:
                continue
            f.seek(start)
            while f.tell() < at:
                here = f.tell()
                if BOOT + FIRST * SECTOR <= here < BOOT + END * SECTOR:
                    f.seek(BOOT + END * SECTOR)
                    continue
                block = f.read(4096)
                if block.strip(b"\0") and not any(a - 4096 < here < a + len(d) for a, d in want.items()):
                    raise AssertionError(f"CHANGED at sector {(here - BOOT) // SECTOR}")


def check_commands(path):
    """Every command that reached the card, by rules written here once more."""
    writes, kinds, commands, counted = 0, set(), 0, None
    for line in path.read_text().splitlines():
        if line.startswith("#"):
            continue
        op, arg, blocks, size = (int(x, 0) for x in line.split())
        commands += 1
        kinds.add(op)
        if op == 6:
            index, value = arg >> 16 & 255, arg >> 8 & 255
            assert arg >> 24 == 3 and arg & 255 == 1, line
            # Never the write cache, 33: see mtk-sd-guard.h
            assert (index, value) in {(175, 1), (185, 0), (185, 1)} or index in (183, 187), line
        elif op in (24, 25):
            assert size == 512 and blocks >= 1 and FIRST <= arg and arg + blocks <= END, f"BAD WRITE {line}"
            assert op == 25 or blocks == 1, line
            assert op == 24 or counted == blocks, f"not told how long: {line}"
            writes += 1
        else:
            assert op in (0, 1, 2, 3, 5, 7, 8, 9, 10, 12, 17, 18, 23), f"BAD COMMAND {line}"
        counted = arg & 0xffff if op == 23 else None
        assert op != 23 or not arg & 0x5fff0000, line
    return commands, writes, kinds


class Phone:
    running = []

    def __init__(self, name, write=None, card=None, faults=0, seed=1, ramdisk="ramdisk.gz", kind="", append=""):
        """KIND of card: "" has reliable write and a cache, NO_REL and NO_CACHE lack one of them"""
        DIR.mkdir(parents=True, exist_ok=True)
        Phone.running.append(self)
        self.name, self.card, self.trace = name, card or DIR / f"{name}.card", DIR / f"{name}.trace"
        self.log = (DIR / f"{name}.log").open("ab")
        env = dict(os.environ, MSDC_TRACE=str(self.trace))
        if write:
            env["MSDC_WRITE"] = write
        if kind:
            env["MSDC_" + kind] = "1"
        if faults:
            env.update(MSDC_FAULTS=str(faults), MSDC_SEED=str(seed))
        self.qemu = subprocess.Popen(
            [QEMU, "-M", "virt", "-cpu", "cortex-a7", "-m", "512", "-nographic", "-net", "none", "-L",
             ROOT / "build/qemu/qemu-10.0.11/pc-bios", "-serial", "mon:stdio", "-kernel", KERNEL, "-initrd", DIR / ramdisk,
             "-append", f"console=ttyAMA0 loglevel=1 panic=1 maphone.tty=ttyAMA0 {append}",
             "-drive", f"if=sd,format=raw,file={self.card}"],
            env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.wait_for_shell()

    def read(self, until, seconds):
        out, deadline = b"", time.monotonic() + seconds
        while not re.search(until, out):
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([self.qemu.stdout], [], [], left)[0]:
                raise AssertionError(f"{self.name}: no answer in {seconds} s, got {out[-400:]!r}")
            piece = os.read(self.qemu.stdout.fileno(), 65536)
            if not piece:
                raise AssertionError(f"{self.name}: the emulator ended, {out[-400:]!r}")
            self.log.write(piece)
            self.log.flush()
            out += piece
        return out

    def wait_for_shell(self, seconds=90):
        self.read(rb"Files in /root|Everything here is in RAM", seconds)

    def send(self, text):
        self.qemu.stdin.write(text.encode() + b"\n")
        self.qemu.stdin.flush()

    def run(self, command, seconds=60):
        """Returns (status, output)."""
        self.send(f"echo BE''GIN; {command}\necho EN''D:$?:")
        out = self.read(rb"END:\d+:", seconds).decode(errors="replace").replace("\r", "")
        body, status = out.split("BEGIN\n", 1)[1].rsplit("END:", 1)
        return int(status.split(":")[0]), body.rsplit("maphone:", 1)[0].rstrip("\n")  # without the prompt and our echo

    def ok(self, command, seconds=60):
        status, out = self.run(command, seconds)
        assert status == 0, f"{self.name}: {command}: {status}: {out}"
        return out

    def fails(self, command, seconds=60):
        status, out = self.run(command, seconds)
        assert status != 0, f"{self.name}: should have failed: {command}: {out}"
        return out

    def guard(self):
        out = self.ok("cat /sys/bus/platform/devices/*.mmc/write_guard")
        return dict(line.split(": ") for line in out.split("\n") if ": " in line)

    def suspend(self):
        """The card goes to sleep and is started again, while programs write."""
        self.ok("echo devices >/sys/power/pm_test; echo freeze >/sys/power/state", 30)
        # Linux wakes the card at the next access, and only then the guard knows it again
        self.ok(f"echo 3 >/proc/sys/vm/drop_caches; dd if={P} of=/dev/null bs=4k count=1")
        assert self.guard()["ready"] == "1"

    def reset(self):
        """What the watchdog does: the chip restarts, the card keeps its power."""
        self.qemu.stdin.write(b"\x01csystem_reset\n\x01c")
        self.qemu.stdin.flush()
        self.wait_for_shell()

    def restart(self, how):
        self.send(how)
        # In one go: on a busy laptop both may arrive together
        self.read(rb"(?s)reboot: Restarting system.*(Files in /root|Everything here is in RAM)", 150)

    def kill(self):
        self.qemu.kill()
        self.qemu.wait()

    def check(self):
        check_card(self.card)
        return check_commands(self.trace)


P = "/dev/mmcblk0"
START = {"preloader": None, "nvram": 7168, "expdb": 175360, "cache": 5193728}


def test_off():
    """Without the property everything is read only, as before."""
    phone = Phone("off")
    assert phone.guard()["writing"] == "off"
    for part in ("", "p1", "p23", "p24", "boot0", "boot1"):
        phone.fails(f"dd if=/dev/zero of={P}{part} bs=4k count=1 conv=fsync")
        assert phone.ok(f"blockdev --getro {P}{part}").strip() == "1"
    phone.fails(f"/mmcraw {P} 24 {FIRST} w 1")
    assert "can't write" in phone.ok("storage")
    phone.kill()
    commands, writes, _ = phone.check()
    assert writes == 0
    return f"{commands} commands"


def test_log():
    """Writing is only logged, with the right verdict, and nothing reaches the card."""
    phone = Phone("log", "log")
    phone.fails(f"dd if=/dev/zero of={P}p24 bs=4k count=4 conv=fsync")
    # One request, one line: no retries, no reset
    assert phone.ok("dmesg | grep guard: | grep -c 'would pass CMD25'").strip() == "1"
    resets = len(re.findall("^0 ", phone.trace.read_text(), re.M))
    phone.fails(f"dd if=/dev/zero of={P}p24 bs=512 count=1 conv=fsync")
    assert len(re.findall("^0 ", phone.trace.read_text(), re.M)) == resets
    about = phone.ok(f"/mmcraw {P} about")
    assert f"[212] {CARD:#x} ({CARD})" in about and "[33] 0x0" in about and "[166] 0x4" in about, about
    phone.fails(f"/mmcraw {P} 24 {FIRST + 5} w 1")
    phone.fails(f"/mmcraw {P} 24 {FIRST - 1} w 1")
    log = phone.ok("dmesg | grep guard: | tail -4")
    assert f"would pass CMD24 0x{FIRST + 5:08x}" in log and f"refused CMD24 0x{FIRST - 1:08x}" in log
    phone.ok(f"dd if={P}p24 of=/dev/null bs=1M count=4")
    phone.kill()
    commands, writes, _ = phone.check()
    assert writes == 0
    return f"{commands} commands"


def test_raw():
    """Raw commands straight at the guard, past the block layer."""
    phone = Phone("raw", "test")
    good = [(24, FIRST, "w 1"), (24, END - 1, "w 1"), (25, FIRST, "w 8 8"), (25, END - 8, "w 8 8"),
            (25, FIRST + 100, "w 8 0x80000008"), (8, 0, "r 1"), (17, 0, "r 1"), (18, 0, "r 8 8"), (17, 7168, "r 1")]
    bad = [(24, FIRST - 1, "w 1"), (24, END, "w 1"), (25, FIRST - 1, "w 8 8"), (25, FIRST - 8, "w 8 8"),
           (25, END - 7, "w 8 8"), (25, END, "w 8 8"), (25, FIRST, "w 8 7"), (25, FIRST, "w 8 9"),
           (25, FIRST, "w 8 0x40000008"), (25, FIRST, "w 8 0x01000008"), (25, FIRST, "w 8"),
           (24, 0, "w 1"), (24, 1, "w 1"), (24, 7168, "w 1"), (24, 58880, "w 1"), (24, CARD - 1, "w 1"),
           (24, 0xffffffff, "w 1"), (25, 0xffffffff, "w 8 8"), (24, FIRST * 512 % 2**32, "w 1"),
           (26, 0, "w 1"), (27, 0, "w 1"), (28, 0, ""), (29, 0, ""), (30, 0, "r 1"), (35, FIRST, ""),
           (36, FIRST + 8, ""), (38, 0, ""), (38, 1, ""), (42, 0, "w 1"), (56, 0, "w 1"), (56, 1, "r 1"),
           (0, 0xf0f0f0f0, ""), (23, 8, ""), (12, 1, ""), (62, 0, ""), (16, 1024, ""),
           (6, 0x03b30100, ""), (6, 0x03b30901, ""), (6, 0x03b30001, ""), (6, 0x03ab0101, ""), (6, 0x03a20101, ""),
           (6, 0x03a10101, ""), (6, 0x031d0101, ""), (6, 0x01210101, ""), (6, 0x03210101, ""), (6, 0x03210001, ""), (6, 0x03200101, ""), (6, 0x03220101, "")]
    for op, arg, rest in good:
        phone.ok(f"/mmcraw {P} {op} {arg} {rest}")
    before = int(phone.guard()["refused"])
    for op, arg, rest in bad:
        phone.fails(f"/mmcraw {P} {op} {arg} {rest}")
        now = int(phone.guard()["refused"])
        # CMD6 for another area never leaves the block driver, and a CMD23 alone counts too
        assert now > before, f"CMD{op} {arg:#x} {rest} failed, but not at the guard"
        before = now
    guard = phone.guard()
    assert (guard["lowest"], guard["highest"]) == (str(FIRST), str(END - 1)), guard
    phone.kill()
    commands, writes, _ = phone.check()
    assert writes == 5, writes
    return f"{len(good)} passed, {len(bad)} refused"


def test_block():
    """The second wall: block devices, and what root can do to them."""
    phone = Phone("block", "on")
    others = ["", *(f"p{n}" for n in range(1, 27) if n != 24), "boot0", "boot1"]
    for part in others:
        assert phone.ok(f"blockdev --getro {P}{part}").strip() == "1", part
        phone.run(f"blockdev --setrw {P}{part}; echo 0 >/sys/block/mmcblk0{part}/force_ro")
        assert phone.ok(f"blockdev --getro {P}{part}").strip() == "1", part
        phone.fails(f"dd if=/dev/zero of={P}{part} bs=4k count=1 conv=fsync,notrunc")
    assert phone.ok(f"blockdev --getro {P}p24").strip() == "0"
    phone.ok(f"dd if=/dev/urandom of={P}p24 bs=1M count=8 conv=fsync")
    size = (END - FIRST) * 512
    phone.ok(f"dd if=/dev/urandom of={P}p24 bs=4k count=1 seek={size // 4096 - 1} conv=fsync")
    phone.fails(f"dd if=/dev/urandom of={P}p24 bs=4k count=2 seek={size // 4096 - 1} conv=fsync")
    phone.fails(f"blkdiscard {P}p24")
    # Root makes userdata longer, over what comes after it: its flag stays, the sectors count
    phone.ok(f"/blkpg {P} del 25 0 0; /blkpg {P} resize 24 {FIRST} {END - FIRST + 2048}")
    assert phone.ok(f"blockdev --getro {P}p24").strip() == "0"
    phone.ok(f"/blkpg {P} write 24 {(END - FIRST) // 8 - 1} 1")
    phone.fails(f"/blkpg {P} write 24 {(END - FIRST) // 8} 1")
    phone.fails(f"/blkpg {P} write 24 {(END - FIRST) // 8 - 1} 2")
    assert "refused operation" in phone.ok("dmesg | tail -30")
    # Partitions of root's own, that reach further than userdata or lie elsewhere
    phone.ok(f"/blkpg {P} del 23 0 0; /blkpg {P} del 24 0 0; /blkpg {P} add 24 {FIRST - 2048} 8192")
    phone.ok(f"/blkpg {P} add 23 {END - 8} 16")
    for part in ("p23", "p24"):
        assert phone.ok(f"blockdev --getro {P}{part}").strip() == "1", part
        phone.fails(f"blockdev --setrw {P}{part}")
        phone.fails(f"dd if=/dev/zero of={P}{part} bs=4k count=1 conv=fsync,notrunc")
    phone.ok(f"/blkpg {P} del 23 0 0; /blkpg {P} del 24 0 0; /blkpg {P} add 24 {FIRST} {END - FIRST}")
    phone.ok(f"/blkpg {P} write 24 0 1; blockdev --rereadpt {P}")
    assert phone.ok(f"for n in 23 24 25; do blockdev --getro {P}p$n; done").split() == ["1", "0", "1"]
    for command in ("24 6000000 w 1", "0 0", "17 0 r 1"):
        assert "not permitted" in phone.fails(f"/mmcraw {P} {command}")
    phone.fails("/mmcraw /dev/mmcblk0boot0 17 0 r 1")
    guard = phone.guard()
    assert (guard["refused"], guard["lowest"], guard["highest"]) == (guard["refused"], str(FIRST), str(END - 1)), guard
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{commands} commands, {writes} writes"


def test_format():
    """Format with our own command, and only with the name of what it wipes."""
    phone = Phone("format", "on")
    assert "not formatted for us" in phone.ok("storage")
    phone.fails("storage format")
    assert "not formatted for us" in phone.ok("storage")
    phone.ok("storage format userdata", 240)
    assert phone.ok("storage").startswith("ready")
    phone.fails("storage format userdata")
    phone.ok("cd /; echo hello >/root/a; storage stop; [ ! -e /root/a ]")
    phone.ok("storage start; [ $(cat /root/a) = hello ]; storage stop; e2fsck -f -n /dev/mmcblk0p24", 120)
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{commands} commands, {writes} writes"


def restarts(name, kind=""):
    """Keep files through clean restarts, and stop cleanly each way."""
    format_card(DIR / f"{name}.card")
    phone = Phone(name, "on", kind=kind)
    # What the block layer was told: FUA writes need reliable write
    assert phone.ok("cat /sys/block/mmcblk0/queue/fua").strip() == str(int(kind != "NO_REL"))
    phone.ok("cd /root; head -c 3000000 /dev/urandom >a; sha1sum a >a.sum; echo hello >b")
    for n, how in enumerate(["reboot", "reboot -f", "kill -TERM 1", "exec 3>>/data/open; reboot", "reboot"]):
        phone.restart(how)
        assert phone.ok("storage").startswith("ready"), phone.ok("storage; cat /tmp/storage.check")
        check = phone.ok("cat /tmp/storage.check")
        assert "clean" in check and "recover" not in check, f"{how}: {check}"
        phone.ok(f"cd /root; sha1sum -c a.sum; [ $(cat b) = hello ]; echo {n} >>log")
    assert phone.ok("cat /root/log").split() == ["0", "1", "2", "3", "4"]
    assert "still there" in phone.ok("cd /root; storage stop")
    phone.fails("echo x >/root/x")
    phone.fails("storage repair")
    phone.ok("storage start; echo x >/root/x")
    phone.ok("cd /; storage stop; [ ! -e /root/a ]")
    phone.ok("e2fsck -f -n /dev/mmcblk0p24", 120)
    phone.kill()
    commands, writes, kinds = phone.check()
    return f"{commands} commands, {writes} writes"


def crashes(name, how, rounds, kind=""):
    """Restart in the middle of writing, every second time after a suspend. What was synced must be there."""
    format_card(DIR / f"{name}.card")
    phone = Phone(name, "on", kind=kind)
    chance = random.Random(name)
    for n in range(rounds):
        phone.ok(f"cd /root; head -c 1000000 /dev/urandom >safe{n}; sha1sum safe{n} >>sums; sync; cat sums >/dev/null")
        phone.send("i=0; while :; do head -c 300000 /dev/urandom >/root/busy$((i % 20)); i=$((i + 1)); [ $((i % 7)) != 0 ] || sync; done &")
        if n % 2:
            phone.suspend()
        time.sleep(1 + 2 * chance.random())
        if how == "reset":
            phone.reset()
        else:
            phone.kill()
            check_card(phone.card)
            phone = Phone(name, "on", phone.card, kind=kind)
        assert phone.ok("storage").startswith("ready"), phone.ok("storage; cat /tmp/storage.check")
        phone.ok("cd /root; sha1sum -c sums")
    phone.ok("cd /; storage stop; e2fsck -f -n /dev/mmcblk0p24", 120)
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{rounds} times, {commands} commands, {writes} writes"


def test_restarts():
    return restarts("restarts")


def test_reset():
    return crashes("reset", "reset", 4)


def test_power():
    return crashes("power", "power", 4)


def test_norel_restarts():
    return restarts("norel_restarts", "NO_REL")


def test_norel_reset():
    return crashes("norel_reset", "reset", 2, "NO_REL")


def test_norel_power():
    return crashes("norel_power", "power", 2, "NO_REL")


def test_nocache_restarts():
    return restarts("nocache_restarts", "NO_CACHE")


def test_nocache_reset():
    return crashes("nocache_reset", "reset", 2, "NO_CACHE")


def test_nocache_power():
    return crashes("nocache_power", "power", 2, "NO_CACHE")


def test_sleep():
    """Suspend puts the card to sleep and starts it again. The guard must learn anew."""
    format_card(DIR / "sleep.card")
    phone = Phone("sleep", "on")
    phone.ok("cd /root; head -c 300000 /dev/urandom >a; sha1sum a >sums; true")
    for n in range(3):
        phone.send("for i in 1 2 3 4 5 6; do head -c 300000 /dev/urandom >/root/busy$i; sync; done &")
        phone.suspend()
        phone.ok(f"cd /root; cp a b{n}; sync; echo 3 >/proc/sys/vm/drop_caches; sha1sum -c sums; cmp a b{n}")
    # Settings are refused at every start of the card, the write cache among them. Nothing else is
    log = phone.ok("dmesg | grep guard:")
    assert "refused CMD6 0x03210101" in log and not re.search("refused CMD(?!6 )|last moment", log), log
    phone.ok("cd /; storage stop; e2fsck -f -n /dev/mmcblk0p24", 120)
    phone.kill()
    commands, writes, kinds = phone.check()
    assert 5 in kinds
    return f"{commands} commands, {writes} writes"


def test_limit():
    """A control group's limit on writing. Within 5 minutes of the start it crashed Linux 7.4, see
    kernel/patches, "blk-throttle"."""
    format_card(DIR / "limit.card")
    phone = Phone("limit", "on")
    phone.ok("until grep -q ready /tmp/storage; do sleep 1; done; cat /proc/uptime; cd /sys/fs/cgroup; "
             "[ -e cgroup.procs ] || mount -t cgroup2 cgroup2 .; cd /sys/fs/cgroup; echo +io >cgroup.subtree_control; mkdir limit; "
             "echo $(cat /sys/block/mmcblk0/dev) wbps=524288 >limit/io.max")
    write = "dd if=/dev/zero of=/root/io bs=64k count=48 oflag=direct 2>&1"
    took = float(re.search(r"copied, ([0-9.]+) s", phone.ok(f"(echo 0 >limit/cgroup.procs; {write})"))[1])
    assert 5 < took < 20, f"3 MB at half a MB a second took {took} s"
    assert float(phone.ok("cut -d' ' -f1 /proc/uptime")) < 250, "too late to see the crash"
    phone.ok("rmdir limit; rm /root/io")
    phone.kill()
    commands, writes, _ = phone.check()
    return f"3 MB in {took:.1f} s"


def test_fill():
    """The program that fills all of userdata on the phone, here only both ends of it."""
    phone = Phone("fill", "on")
    last = (END - FIRST) // 2048 - 20
    for part in ("", "p23", "p25", "p7"):
        assert "is not userdata" in phone.fails(f"/fill check {P}{part} 1 0 1"), part
        phone.fails(f"/fill write {P}{part} 1 0 1")
    for first in (0, last):
        phone.ok(f"/fill write {P}p24 7 {first} 21")
        assert "OK: check" in phone.ok(f"/fill check {P}p24 7 {first} 21")
    assert "WRONG" in phone.fails(f"/fill check {P}p24 8 0 1")
    with phone.card.open("r+b") as f:  # one bit turns in the chip, near the end
        f.seek(BOOT + (END - 1) * SECTOR + 9)
        byte = f.read(1)[0]
        f.seek(-1, os.SEEK_CUR)
        f.write(bytes([byte ^ 4]))
    found = phone.fails(f"/fill check {P}p24 7 {last} 21")
    assert f"WRONG at sector {END - FIRST - 1} of userdata, byte 8" in found and "0 errors, 1 wrong" in found, found
    guard = phone.guard()
    assert (guard["lowest"], guard["highest"]) == (str(FIRST), str(END - 1)), guard
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{commands} commands, {writes} writes"


def test_hash():
    """The script that hashes the phone's storage: it must see a change, and where."""
    import hash_storage as h
    phone = Phone("hash", "on")
    h.SKIP = {name for name, size in SIZES.items() if size > 7000 and name != "nvram"}  # the emulator is slow
    h.HASHES, h.BACKUP, h.phone = DIR / "hashes", DIR / "no-backup", lambda command: phone.ok(command, 120)
    h.check_battery = lambda least: None  # the emulator has none
    h.print = lambda text: phone.log.write(f"{text}\n".encode())  # only what this module prints

    def run(*args):
        sys.argv = ["hash_storage.py", *args]
        try:
            h.main()
        except SystemExit as end:
            return end.code

    assert run("before") is False
    phone.ok("dd if=/dev/urandom of=/dev/mmcblk0p24 bs=1M count=4 conv=fsync")
    assert run("after", "before") is False
    changes = {7168 + 77: "nvram", 58880 + 767: "lk", 33: "first 34 sectors", CARD - 500: "last 1024 sectors"}

    def flip():
        with phone.card.open("r+b") as f:
            for at in changes:
                f.seek(BOOT + at * SECTOR)
                old = f.read(1)[0]
                f.seek(-1, os.SEEK_CUR)
                f.write(bytes([old ^ 1]))

    flip()
    assert run("wrong", "before") is True
    now, before = (json.loads((DIR / f"hashes/{name}.json").read_text()) for name in ("wrong", "before"))
    assert {name for name in now if now[name] != before[name]} == set(changes.values()), now
    flip()
    with phone.card.open("r+b") as f:  # the second table's entries
        f.seek(BOOT + (CARD - 1024) * SECTOR + 40)
        f.write(b"\x77")
    try:
        h.check_tables()
    except AssertionError as error:
        assert "checksum of the entries" in str(error)
    else:
        raise AssertionError("a damaged second table was not noticed")
    with phone.card.open("r+b") as f:
        f.seek(BOOT + (CARD - 1024) * SECTOR)
        f.write(second_table())
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{commands} commands, {writes} writes"


def test_damage():
    """A file system that is damaged, or whose check never ends: the shell comes up anyway."""
    card = DIR / "damage.card"
    format_card(card)
    phone = Phone("damage", "on")
    phone.ok("cd /root; for n in 1 2 3; do head -c 200000 /dev/urandom >f$n; done; sha1sum f* >sums; cd /; storage stop")
    phone.kill()
    good = Phone("damage", "on", card, ramdisk="ramdisk-hang.gz")  # its e2fsck sleeps for ever
    assert "not started" in good.ok("storage") and "RAM" in good.ok(". /etc/profile")
    for command in ("start", "repair", "format userdata", "stop"):
        assert "busy" in good.fails(f"storage {command}"), command
    started = time.monotonic()
    good.restart("reboot")
    assert time.monotonic() - started < 60
    good.kill()
    with card.open("r+b") as f:  # inodes of the first group, the root folder's among them
        start = BOOT + FIRST * SECTOR
        f.seek(start + 4096)
        table = struct.unpack("<I", f.read(64)[8:12])[0]
        f.seek(start + table * 4096 + 256)
        f.write(random.Random(5).randbytes(256))
    phone = Phone("damage", "on", card)
    assert "storage repair" in phone.ok("storage"), phone.ok("storage")
    phone.ok("storage repair", 120)
    assert phone.ok("storage").startswith("ready")
    phone.ok("cd /; storage stop")
    phone.kill()
    with card.open("r+b") as f:  # the superblock
        f.seek(BOOT + FIRST * SECTOR + 1024)
        f.write(bytes(1024))
    phone = Phone("damage", "on", card)
    assert "not formatted for us" in phone.ok("storage")
    phone.ok("storage repair", 120)
    assert phone.ok("storage").startswith("ready")
    phone.kill()
    commands, writes, _ = phone.check()
    return f"{commands} commands, {writes} writes"


def faults(seed):
    """Commands get lost, answers damaged, transfers cut short: still no write elsewhere."""
    phone = Phone(f"faults{seed}", "test", faults=40, seed=seed)
    wrong = 0
    for n in range(8):
        phone.run("head -c 1000000 /dev/urandom >/tmp/a; echo 3 >/proc/sys/vm/drop_caches")
        failed = phone.ok(f"e=0; i=0; while [ $i -lt 60 ]; do dd if=/tmp/a of={P}p24 bs=16k count=1 skip=$i seek=$(({n * 100} + i)) "
                  "conv=fsync,notrunc 2>/dev/null || e=$((e + 1)); i=$((i + 1)); done; echo $e", 120)
        phone.run("echo 3 >/proc/sys/vm/drop_caches")
        status, out = phone.run(f"dd if={P}p24 bs=16k skip={n * 100} count=60 2>/dev/null >/tmp/b || echo unread; head -c 983040 /tmp/a | cmp - /tmp/b", 120)
        assert status == 0 or "unread" in out or failed.strip() != "0", f"damaged without an error: {out}"
        wrong += status != 0
        phone.run(f"/mmcraw {P} 24 {FIRST - 1} w 1; /mmcraw {P} 25 {END - 4} w 8 8")
    lost = phone.trace.read_text().count("# lost")
    errors = phone.ok("dmesg | grep -c mmc")
    phone.kill()
    commands, writes, _ = phone.check()
    assert lost > 5 and writes > 400, (lost, writes)
    return f"{lost} lost commands, {writes} writes, {wrong} of 8 files could not be read back, {errors.strip()} messages"


def test_faults1():
    return faults(1)


def test_faults2():
    return faults(2)


def changed(at, data, fix=True):
    """A change in the partition table. FIX: with checksums that are right again"""
    def change(f):
        gpt = bytearray(table())
        gpt[at:at + len(data)] = data
        if fix:
            struct.pack_into("<I", gpt, 512 + 88, zlib.crc32(gpt[1024:1024 + 26 * 128]))
            struct.pack_into("<I", gpt, 512 + 16, 0)
            struct.pack_into("<I", gpt, 512 + 16, zlib.crc32(gpt[512:512 + 92]))
        f.seek(BOOT)
        f.write(gpt)
    return change


def tables(names):
    cases = {
        "start": (changed(1024 + 23 * 128 + 32, struct.pack("<Q", FIRST - 8)), CARD),
        "end": (changed(1024 + 23 * 128 + 40, struct.pack("<Q", END)), CARD),
        "name": (changed(1024 + 23 * 128 + 56, b"U"), CARD),
        "other": (changed(1024 + 1 * 128 + 16, b"\x77"), CARD),
        "broken": (changed(1024 + 5 * 128 + 41, b"\x77", fix=False), CARD),
        "size": (None, CARD - 1024),
    }
    for name in names:
        change, sectors = cases[name]
        card = DIR / f"table-{name}.card"
        DIR.mkdir(parents=True, exist_ok=True)
        make_card(card, change, sectors)
        phone = Phone(f"table-{name}", "test", card)
        guard = phone.guard()
        assert guard["ready"] == "0", (name, guard)
        phone.fails(f"/mmcraw {P} 24 {FIRST + 8} w 1")
        phone.fails(f"[ -b {P}p24 ] && dd if=/dev/zero of={P}p24 bs=4k count=1 conv=fsync")
        phone.kill()
        commands, writes, _ = check_commands(phone.trace)
        assert writes == 0, name
        card.unlink()
    return ", ".join(names)


def test_tables1():
    return tables(["start", "end", "name"])


def test_tables2():
    return tables(["other", "broken", "size"])


def add_tools():
    """Our RAM disk, and the test programs in a second archive behind it."""
    sys.path.insert(0, str(ROOT / "scripts"))
    sys.dont_write_bytecode = True
    import gzip
    import build_image
    extra = [(name, 0o100755, (0, 0), (ROOT / "build" / name).read_bytes()) for name in ("mmcraw", "blkpg", "fill")]
    image = (ROOT / "build/maphone-ramdisk.cpio.gz").read_bytes()
    (DIR / "ramdisk.gz").write_bytes(image + gzip.compress(build_image.cpio(extra), mtime=0))
    extra.append(("bin/e2fsck", 0o100755, (0, 0), b"#!/bin/sh\ntrap '' TERM\nwhile :; do sleep 9; done\n"))
    (DIR / "ramdisk-hang.gz").write_bytes(image + gzip.compress(build_image.cpio(extra), mtime=0))


def main():
    tests = {name[5:]: f for name, f in globals().items() if name.startswith("test_")}
    wanted = sys.argv[1:] or list(tests)
    if set(wanted) - set(tests):
        sys.exit(f"{__doc__}\nTests: {' '.join(tests)}")
    shutil.rmtree(DIR, ignore_errors=True)
    DIR.mkdir(parents=True)
    add_tools()

    def one(name):
        started = time.monotonic()
        try:
            if not name.startswith("tables"):
                make_card(DIR / f"{name}.card")
            result, good = tests[name](), True
        except Exception as error:
            result, good = f"{type(error).__name__}: {error}", False
        print(f"{'OK  ' if good else 'FAIL'} {name}: {result} ({time.monotonic() - started:.0f} s)", flush=True)
        for phone in Phone.running:
            if phone.name == name:
                phone.kill()
        if good:
            (DIR / f"{name}.card").unlink(missing_ok=True)
        return good

    with ThreadPoolExecutor(max(1, min(6, (os.cpu_count() or 2) - 2))) as pool:
        results = list(pool.map(one, wanted))
    print(f"{sum(results)} of {len(results)} passed")
    sys.exit(not all(results))


if __name__ == "__main__":
    main()
