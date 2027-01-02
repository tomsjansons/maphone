#!/usr/bin/env python3
"""Put Alpine Linux on the phone, next to the files in /root.

Usage: tools/venv/bin/python scripts/install_alpine.py [--again]

Downloads the version in rootfs/lib/alpine/release into build/, checks its hash and sends it over
the cable. The phone checks the hash once more, unpacks it and starts it. --again DELETES an Alpine
that is there, with everything installed in it. /root stays.
Without a laptop, over Wi-Fi: "alpine install" on the phone does the same.
"""
import hashlib
import re
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
RELEASE = dict(re.findall(r"^(\w+)=(.*)$", (HERE.parent / "rootfs/lib/alpine/release").read_text(), re.M))


def run(script, *args):
    done = subprocess.run([sys.executable, HERE / script, *args], capture_output=True, text=True)
    return done.returncode, (done.stdout + done.stderr).strip()


def phone(command):
    """In the background there, as the serial port is only patient for 20 seconds."""
    status, said = run("run_on_phone.py", f"rm -f /tmp/install.done; (({command}) </dev/null >/tmp/install.log 2>&1; "
                                             "echo $? >/tmp/install.done) &")
    if status:
        sys.exit(said)
    for _ in range(300):
        time.sleep(1)
        status, said = run("run_on_phone.py", "cat /tmp/install.done 2>/dev/null && cat /tmp/install.log")
        if not status:
            code, _, text = said.partition("\n")
            if code != "0":
                sys.exit(text or f"failed: {command}")
            return text
    sys.exit(f"no end of: {command}")


def main():
    if sys.argv[1:] not in ([], ["--again"]):
        sys.exit(__doc__)
    file = HERE.parent / "build" / RELEASE["url"].rsplit("/", 1)[1]
    if not file.exists():
        print(f"downloading {RELEASE['url']}")
        file.write_bytes(urllib.request.urlopen(RELEASE["url"], timeout=60).read())
    if hashlib.sha256(file.read_bytes()).hexdigest() != RELEASE["sha256"]:
        sys.exit(f"{file} has the wrong hash, delete it and try again")
    if sys.argv[1:]:
        print(phone("alpine stop; [ ! -e /data/alpine ] || alpine remove"))
    status, said = run("push_to_phone.py", str(file), "/tmp/alpine.tar.gz")
    print(said)
    if status:
        sys.exit(1)
    print(phone("alpine install /tmp/alpine.tar.gz; s=$?; rm -f /tmp/alpine.tar.gz; [ $s = 0 ] && alpine start"))


if __name__ == "__main__":
    main()
