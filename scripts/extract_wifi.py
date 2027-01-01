#!/usr/bin/env python3
"""Take the radio firmware and this phone's Wi-Fi calibration out of the backup.

Usage: extract_wifi.py backup/a30/full OUTDIR

Only reads the backup, with debugfs from e2fsprogs. Writes OUTDIR/mediatek/mt6580:

patch_1_1.bin, patch_1_0.bin   changes to the firmware in the radio block's ROM
wifi.bin                       the Wi-Fi firmware
calibration.bin                this phone's MAC address, power and crystal settings

None of it is ours to publish, and the last one identifies the phone. Keep OUTDIR out
of git, and images made with it.
"""
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

FIRMWARE = (
    ("/firmware/ROMv2_lm_patch_1_1_hdr.bin", "patch_1_1.bin",
     "4e0599e822b0c0313ac368d98457adfb99d788493373320eb6f4c1b472d400b1"),
    ("/firmware/ROMv2_lm_patch_1_0_hdr.bin", "patch_1_0.bin",
     "8a688b762e35d26fdd6927dd30fdd24cf9c79341055783af4cbf203c3d048415"),
    ("/firmware/WIFI_RAM_CODE_6580", "wifi.bin",
     "43888de064be13aa35fddc13378c93b08aef0672bf9710826165d660008546a6"),
)
CALIBRATION = "/APCFG/APRDEB/WIFI"


def read(image, path):
    """Return a file from an ext4 image."""
    tool = shutil.which("debugfs", path=os.environ["PATH"] + ":/usr/sbin:/sbin")
    if not tool:
        sys.exit("debugfs is missing, install e2fsprogs")
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "file"
        subprocess.run([tool, "-R", f"dump {path} {out}", image], check=True,
                       stderr=subprocess.DEVNULL)
        if not out.exists() or not out.stat().st_size:
            sys.exit(f"{image} has no {path}")
        return out.read_bytes()


def check_calibration(data):
    """Refuse anything but what the driver was written for. Never prints values."""
    checksum = 0
    for i, byte in enumerate(data[:512]):
        checksum = checksum ^ byte if i & 1 else checksum + byte & 0xFF
    u16 = lambda at: int.from_bytes(data[at:at + 2], "little")
    u32 = lambda at: int.from_bytes(data[at:at + 4], "little")
    mac = data[4:10]
    for good, problem in (
        (len(data) == 514 and data[512] == 0xAA, "has another layout"),
        (data[513] == checksum, "has a wrong checksum"),
        (u16(0) == 0x0104 and u16(2) <= 0x0200, "has another version"),
        (any(mac) and not mac[0] & 3, "has no MAC address"),
        (data[196] == 1 and any(data[12:34]), "has no transmit power"),
        (max(data[12:34]) <= 40, "has transmit power above 20 dBm"),
        (data[198] == 1 and 0 < max(data[199:202]) <= 40, "has no limits for channels 1 and 11"),
        (data[468] == 0, "has power offsets, which nobody has understood yet"),
        (not u32(124) >> 27 & 1 or u32(80), "has radio settings that the stock driver would complete"),
    ):
        if not good:
            sys.exit(f"the calibration {problem}")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    backup, out = Path(sys.argv[1]), Path(sys.argv[2]) / "mediatek/mt6580"
    os.umask(0o077)
    out.mkdir(parents=True, exist_ok=True)
    for path, name, sha256 in FIRMWARE:
        data = read(backup / "vendor.bin", path)
        if hashlib.sha256(data).hexdigest() != sha256:
            sys.exit(f"{path} is another version than the one we know")
        (out / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")
    data = read(backup / "nvdata.bin", CALIBRATION)
    check_calibration(data)
    (out / "calibration.bin").write_bytes(data[:512])
    print("calibration.bin: 512 bytes, this phone's own, checksum and ranges fine")


if __name__ == "__main__":
    main()
