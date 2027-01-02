#!/usr/bin/env python3
"""Throw random input at the pure parts of our shell programs, in rootfs/lib/*/core.sh.

Usage: scripts/fuzz_shell_cores.py [SEED]

Runs them in the same BusyBox as on the phone, in a container. Each answer is compared with what
it must be, worked out here in another way. Takes about a minute. Needs docker or podman.
"""
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKERS = 4


def quoted(*words):
    return b" ".join(b"'" + word.replace(b"'", b"'\\''") + b"'" for word in words)


def run(module, script, data=b""):
    """Run a shell SCRIPT after the MODULE's core in the container. DATA is its input."""
    with tempfile.TemporaryDirectory() as directory:
        Path(directory, "script").write_bytes(b". /lib/ours/%s/core.sh\n" % module.encode() + script)
        done = subprocess.run(["docker", "run", "--rm", "-i", "--network", "none", "-v", f"{ROOT}/rootfs/lib:/lib/ours:ro",
                               "-v", f"{directory}:/work:ro", "alpine:3.23", "sh", "/work/script"],
                              input=data, capture_output=True)
    errors = [line for line in done.stderr.decode(errors="replace").splitlines() if "Emulate Docker" not in line]
    if done.returncode or errors:
        sys.exit(f"the shell complained: {errors[:5]}, {done.returncode}")
    return done.stdout


def expect(good, *what):
    if not good:
        sys.exit(f"FAIL: {what}")


# --- autosleep
def number(text):
    return int(text) if re.fullmatch(rb"[0-9]{1,17}", text) else None


def autosleep_model(waited, pause, sent, limit, dark, battery, sound, now):
    limit, now = number(limit), number(now)
    traffic = max(0, now - sent) if now is not None else 0
    sent = now or 0
    needed = not limit or dark == b"0" or battery != b"Discharging" or sound == b"active" or traffic >= pause
    if needed:
        return 0, 5, sent, b"stay"
    if waited + pause >= limit:
        return 0, pause, sent, b"sleep"
    return waited + pause, pause, sent, b"stay"


def junk(rng, size):
    data = bytes(rng.randrange(1, 256) for _ in range(rng.randrange(size + 1)))
    return data.translate(None, b"\n")


def autosleep_case(rng):
    odd = lambda *usual: rng.choice(usual) if rng.random() < 0.95 else junk(rng, 20)
    sent = rng.choice((0, rng.randrange(100), rng.randrange(10**rng.randrange(1, 17))))
    return (rng.choice((0, 5, 55, rng.randrange(10**6))), rng.choice((5, 10, 20, 40, 80, 160, 320)), sent,
            odd(b"60", b"0", b"060", b"", b"%d" % rng.randrange(1000)), odd(b"0", b"4", b"4", b"4", b""),
            odd(b"Discharging", b"Discharging", b"Discharging", b"Charging", b"Full", b""),
            odd(b"", b"", b"", b"active"), odd(b"%d" % sent, b"%d" % (sent + rng.randrange(400)), b"", b"7"))


# Found while writing and fuzzing, or obvious
AUTOSLEEP_FIXED = (
    (55, 5, 7, b"60", b"4", b"Discharging", b"", b"7"),     # sleeps
    (55, 5, 7, b"60", b"4", b"Discharging", b"", b"12"),    # a download
    (55, 5, 7, b"60", b"4", b"Discharging", b"", b"11"),    # a little traffic
    (55, 5, 0, b"60", b"4", b"Discharging", b"", b""),      # no Wi-Fi
    (55, 5, 900, b"60", b"4", b"Discharging", b"", b"3"),   # the counter began again
    (55, 5, 0, b"9" * 30, b"4", b"Discharging", b"", b""),  # no such number
    (80, 5, 618751, b"0", b"", b"Full", b"", b"07"),        # zeros in front
    (55, 5, 3, b"60", b"4", b"Discharging", b"", b"08"),
    (55, 5, 3, b"60", b"4", b"Discharging", b"", b"000"),
)


def fuzz_autosleep(rng, count):
    cases = [*AUTOSLEEP_FIXED, *(autosleep_case(rng) for _ in range(count))]
    words = (quoted(*(x if isinstance(x, bytes) else b"%d" % x for x in case)) for case in cases)
    out = run("autosleep", b"""answer() { after_pause "$@"; echo "$waited $pause $sent $action"; }\n""" +
              b"".join(b"answer " + w + b"\n" for w in words)).splitlines()
    expect(len(out) == len(cases), "answers", len(out), len(cases))
    for case, answer in zip(cases, out):
        expect(answer == b"%d %d %d %s" % autosleep_model(*case), case, answer)
    return len(cases)


def check_attempts():
    out = run("autosleep", b"p=5; for r in failed failed failed failed failed failed failed slept; do "
              b"after_attempt $p $r; p=$pause; echo $p; done").split()
    expect([int(x) for x in out] == [10, 20, 40, 80, 160, 320, 320, 5], out)


def fuzz_counts(rng, count):
    tables, wants = [], []
    for _ in range(count):
        big = lambda: rng.randrange(2 ** rng.randrange(1, 33))
        segments, datagrams = big(), big()
        values = {"Tcp": {"InSegs": big(), "OutSegs": segments, "MaxConn": -1, "OutRsts": rng.randrange(segments + 1)},
                  "Udp": {"InDatagrams": big(), "OutDatagrams": datagrams, "MemErrors": 0},
                  "Icmp": {"OutMsgs": big(), "OutEchoReps": big()}, "UdpLite": {"OutDatagrams": big()}}
        wants.append(segments - values["Tcp"]["OutRsts"] + datagrams)
        table = ""
        for name, fields in rng.sample(sorted(values.items()), len(values)):
            fields = rng.sample(sorted(fields.items()), len(fields))
            table += f"{name}: {' '.join(k for k, _ in fields)}\n{name}: {' '.join(str(v) for _, v in fields)}\n"
        tables.append(table.encode())
    out = run("autosleep", b"".join(b"sent_count <<'X'\n" + table + b"X\n" for table in tables)).split()
    expect([int(x) for x in out] == wants, "counts", next((t for t, o, w in zip(tables, out, wants) if int(o) != w), out))
    return count


# --- wifi
def text(rng):
    size = rng.choice((0, 1, 7, 8, 20, 32, 33, 63, 64, rng.randrange(90)))
    kind = rng.random()
    if kind < 0.3:
        return junk(rng, size)
    letters = (b"\"'\\$`#{}=; \t*%-\r" if kind < 0.6 else bytes(range(32, 127)) if kind < 0.9 else "aé€😀".encode())
    return bytes(rng.choice(letters) for _ in range(size))


def problem_model(name, password):
    if not 1 <= len(name) <= 32:
        return b"a name has"
    if password and not 8 <= len(password) <= 63:
        return b"a password has"
    if re.search(rb"[\x00-\x1f\x7f]", password):
        return b"a password can't"
    return b""


WIFI_FIXED = ((b"home", b"password\r"), (b"caf\xc3\xa9" * 6, b"12345678"), (b"-n", b"%s%n\\\\\"#\" x"), (b"a\tb", b""),
              ("é".encode() * 17, b"12345678"), (b" two ", b"  spaces  "))


def fuzz_logins(rng, count):
    cases = [*WIFI_FIXED, *((text(rng), text(rng)) for _ in range(count))]
    out = run("wifi", b"".join(b"login_problem " + quoted(*case) + b"; echo\n" for case in cases))
    answers = re.split(rb"(?<=\n)", out)[:-1]
    at = 0
    for case in cases:
        want = problem_model(*case)
        if want:
            expect(answers[at].startswith(want), case, answers[at])
            at += 1
        expect(answers[at] == b"\n", case, answers[at])
        at += 1
    expect(at == len(answers), "more answers than questions")
    return len(cases)


def fuzz_networks(rng, count):
    cases = [c for c in (*WIFI_FIXED, *((text(rng), text(rng)) for _ in range(count))) if not problem_model(*c)]
    hidden = [rng.choice((b"", b"hidden")) for _ in cases]
    out = run("wifi", b"".join(b"network " + quoted(*case, word) + b"\n" for case, word in zip(cases, hidden)))
    # Read as the supplicant does: line by line, a quoted value from the first quote to the last
    blocks = out.split(b"network={\n")[1:]
    expect(len(blocks) == len(cases), "blocks", len(blocks), len(cases))
    for (name, password), word, block in zip(cases, hidden, blocks):
        lines = block.split(b"\n")
        expect(lines[-2:] == [b"}", b""], name, block)
        values = dict(line.split(b"=", 1) for line in lines[:-2])
        expect(len(values) == len(lines) - 2 and bytes.fromhex(values[b"ssid"].decode()) == name, name, block)
        expect(values.get(b"scan_ssid") == (b"1" if word else None), name, word, block)
        if password:
            psk = values.pop(b"psk")
            expect(psk[psk.index(b'"') + 1:psk.rindex(b'"')] == password, password, block)
            expect(values.pop(b"ieee80211w") == b"1" and values[b"key_mgmt"] != b"NONE", block)
        else:
            expect(values[b"key_mgmt"] == b"NONE" and b"psk" not in values, block)
    return len(cases)


def fuzz_scans(rng, count):
    def line(number):
        if rng.random() < 0.1:
            return b"junk%d" % number + junk(rng, 40)
        flags = rng.choice((b"[WPA2-PSK-CCMP][ESS]", b"[WPA2-SAE-CCMP][ESS]", b"[WPA2-PSK+SAE-CCMP]", b"[ESS]", b"[WEP][ESS]"))
        return b"\t".join((b"02:00:00:00:00:00", b"%d" % rng.randrange(2412, 2485), b"-%d" % rng.randrange(20, 100), flags,
                           text(rng).translate(None, b"\t\n")))
    lines = [line(i) for i in range(count)]
    out = run("wifi", b"scan_list", b"bssid / frequency\n" + b"\n".join(lines) + b"\n").splitlines()
    shown = [line for line in out if b" dBm  channel " in line]
    strengths = [int(line.split(b" dBm")[0]) for line in shown]
    expect(strengths == sorted(strengths, reverse=True), "not in order")
    good = [line for line in lines if line.startswith(b"02:")]
    expect(len(shown) == len(lines), "networks", len(shown), len(lines))
    for lock, flag in ((b"WPA2/3", b"PSK+SAE"), (b"WPA3", b"[WPA2-SAE"), (b"WEP", b"[WEP")):
        want = sum(flag in line for line in good)
        have = sum(re.search(rb"channel +[\d.]+  " + re.escape(lock) + rb" +", line) is not None for line in shown)
        expect(have == want, lock, have, want)
    return count


def main():
    seed = int(sys.argv[1]) if len(sys.argv) > 1 else random.randrange(10**9)
    print(f"seed {seed}", flush=True)
    check_attempts()
    jobs = [("autosleep", fuzz_autosleep, 150_000)] * 4 + [("logins", fuzz_logins, 100_000)] * 2 + \
           [("networks", fuzz_networks, 6_000)] * 2 + [("scans", fuzz_scans, 20_000), ("counts", fuzz_counts, 4_000)]
    done = {}
    with ThreadPoolExecutor(WORKERS) as pool:
        running = [(name, pool.submit(job, random.Random(f"{seed} {i}"), count)) for i, (name, job, count) in enumerate(jobs)]
        for name, job in running:
            done[name] = done.get(name, 0) + job.result()
    print("OK:", ", ".join(f"{count} {name}" for name, count in done.items()))


if __name__ == "__main__":
    main()
