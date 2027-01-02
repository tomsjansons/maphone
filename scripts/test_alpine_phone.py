#!/usr/bin/env python3
"""Restart the phone again and again, and check Alpine each time.

Usage: tools/venv/bin/python scripts/test_alpine_phone.py starts ROUNDS
       tools/venv/bin/python scripts/test_alpine_phone.py apk ROUNDS

Needs a test build on the phone, and Alpine on it. "starts" uses reboot and says how long each
start took. "apk" lets the watchdog end the phone while apk installs and removes packages. For that
scripts/share_internet.py has to run, or another way to the internet. Stops at the first fault.
"""
import re
import sys

from test_storage_phone import check, come_back, healthy, phone, wait

PROXY = "http_proxy=http://10.213.77.2:3128 https_proxy=http://10.213.77.2:3128"
PACKAGES = "nano tree file htop"


def alpine_runs():
    phone("touch /tmp/keep", 5)
    result = check()
    if not wait(lambda: phone("cat /tmp/alpine 2>/dev/null; true", 3).strip(), 60):
        sys.exit("FAIL: nobody started Alpine")
    said = phone("cat /tmp/alpine; alpine run cat /etc/alpine-release", 3).split()
    if said[:1] != ["running"] or len(said) != 2:
        sys.exit(f"FAIL: {said}")
    return result


def long(command, seconds):
    """For more than the serial port's patience"""
    phone(f"rm -f /tmp/done; (({command}) >/tmp/said 2>&1; echo $? >/tmp/done) &")
    if not wait(lambda: phone("cat /tmp/done 2>/dev/null; true", 3).strip(), seconds):
        sys.exit(f"FAIL: no end of {command}")
    return phone("cat /tmp/done", 3).strip(), phone("cat /tmp/said", 3).strip()


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("starts", "apk"):
        sys.exit(__doc__)
    how, rounds = sys.argv[1], int(sys.argv[2])
    print(f"start: {alpine_runs()}", flush=True)
    for n in range(1, rounds + 1):
        state = healthy()
        if how == "starts":
            phone("(sleep 1; reboot) >/dev/null 2>&1 &")
            come_back(30)
            result = alpine_runs()
            times = dict(re.findall(r"\[ *([\d.]+)\] (maphone: shell|storage: ready|alpine: running)", phone("dmesg")))
            print(f"{n}: {result}, {', '.join(f'{what} at {at} s' for at, what in times.items())}, {state}", flush=True)
            if result != "clean":
                sys.exit("FAIL: that was not a clean stop")
            continue
        phone(f"(alpine run env {PROXY} sh -c 'while :; do apk add {PACKAGES} && echo added; apk del {PACKAGES}; done' >/root/apk.log 2>&1) &")
        phone("rm /tmp/keep")
        come_back(110)
        result = alpine_runs()
        added = phone("grep -c ^added /root/apk.log; true").strip()
        before = long("alpine run apk audit --system", 60)
        code, said = long(f"alpine run env {PROXY} apk fix", 120)
        if code != "0" or "ERROR" in said:
            sys.exit(f"FAIL: apk fix: {said}")
        left = long("alpine run apk audit --system", 60)
        if left != ("0", ""):
            sys.exit(f"FAIL: still not as it should be: {left}")
        code, said = long(f"alpine run env {PROXY} sh -c 'apk add {PACKAGES} && file /usr/bin/nano && apk del {PACKAGES}'", 120)
        if code != "0" or "ELF" not in said:
            sys.exit(f"FAIL: {said}")
        print(f"{n}: {result}, installed {added} times before, {len(before[1].splitlines())} files to repair, {state}", flush=True)
    print(f"OK: {rounds} times {how}")


if __name__ == "__main__":
    main()
