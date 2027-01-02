#!/usr/bin/env python3
"""Install, start, stop, damage and crash Alpine on our kernel in QEMU.

Usage: test_alpine_emulator.py [TEST...]     all tests if none is named
       test_alpine_emulator.py --ramdisk [SECONDS]
           only make build/crash-ramdisk.cpio.gz, for an image that crashes each time it mounts
           userdata, or SECONDS later, see docs/build.md

Needs what scripts/test_storage_emulator.py needs, as it uses the same card, and build/sandbox_test.
Downloads Alpine and a few of its packages once. Logs are in build/storage-test.
"""
import gzip
import hashlib
import re
import shutil
import sys
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.dont_write_bytecode = True
import build_image
import test_storage_emulator as storage
from test_storage_emulator import DIR, ROOT, Phone, check_card, check_commands, format_card, make_card

RELEASE = dict(re.findall(r"^(\w+)=(.*)$", (ROOT / "rootfs/lib/alpine/release").read_text(), re.M))
BRANCH = RELEASE["url"].split("/releases/")[0] + "/main/armv7/"
PACKAGES = ROOT / "build/alpine-packages"
WANTED = ("tree", "openrc", "openrc-user", "libcap2", "ifupdown-ng", "bridge")  # with what they need
# The same place as on the phone: after the console's 64 KB. Linux leaves the last MB alone.
RECORD = ("mem=511M ramoops.mem_address=0x5ff00000 ramoops.mem_size=0x11000 ramoops.console_size=0x10000 "
          "ramoops.pmsg_size=0x1000 ramoops.record_size=0 ramoops.ftrace_size=0 maphone.reset=2")
# Ends the kernel in a real panic, with nothing but ordinary files: out of memory in a small group
CRASH = b"""
echo 2 >/proc/sys/vm/panic_on_oom
mount -t cgroup2 cgroup2 /sys/fs/cgroup 2>/dev/null
echo +memory >/sys/fs/cgroup/cgroup.subtree_control
mkdir -p /sys/fs/cgroup/crash
echo 2000000 >/sys/fs/cgroup/crash/memory.max
echo $$ >/sys/fs/cgroup/crash/cgroup.procs
head -c 30000000 /dev/zero | tail -c 30000000 >/dev/null
"""
# Takes the place of "storage", and crashes once userdata is mounted
CRASHING_STORAGE = (b"#!/bin/sh\n[ \"$1\" != start ] || { until grep -q ' /data ext4' /proc/mounts; do :; done; sh /crash; } &\n"
                    b"exec /bin/storage.real \"$@\"\n")
# Takes the place of "alpine", and hangs at each start as long as there is a file /root/hang
HANGING_ALPINE = b"""#!/bin/sh
[ "$1" != start ] || while [ -e /root/hang ]; do sleep 0.2; done
exec /bin/alpine.real "$@"
"""


def download():
    """Alpine, its index and a few packages. Their signatures are checked by apk, in the test."""
    PACKAGES.mkdir(parents=True, exist_ok=True)
    release = ROOT / "build" / RELEASE["url"].rsplit("/", 1)[1]
    names = {release: RELEASE["url"], PACKAGES / "APKINDEX.tar.gz": BRANCH + "APKINDEX.tar.gz"}
    for path, url in names.items():
        if not path.exists():
            path.write_bytes(urllib.request.urlopen(url, timeout=60).read())
    assert hashlib.sha256(release.read_bytes()).hexdigest() == RELEASE["sha256"], f"{release} is damaged"
    import io
    import tarfile
    with tarfile.open(fileobj=io.BytesIO(gzip.decompress((PACKAGES / "APKINDEX.tar.gz").read_bytes())), ignore_zeros=True) as tar:
        index = tar.extractfile("APKINDEX").read().decode()
    versions = dict(re.findall(r"^P:(.*)\nV:(.*)$", index, re.M))
    for name in WANTED:
        path = PACKAGES / f"{name}-{versions[name]}.apk"
        if not path.exists():
            path.write_bytes(urllib.request.urlopen(BRANCH + path.name, timeout=60).read())
    return release


def add_tools():
    release = download()
    program, plain, folder = 0o100755, 0o100644, 0o40755
    image = (ROOT / "build/maphone-ramdisk.cpio.gz").read_bytes()
    extra = [("alpine.tar.gz", plain, (0, 0), release.read_bytes()), ("repo", folder, (0, 0), b""), ("repo/armv7", folder, (0, 0), b""),
             ("crash", plain, (0, 0), CRASH), ("sandbox_test", program, (0, 0), (ROOT / "build/sandbox_test").read_bytes())]
    extra += [(f"repo/armv7/{p.name}", plain, (0, 0), p.read_bytes()) for p in sorted(PACKAGES.iterdir())]
    (DIR / "alpine.gz").write_bytes(image + gzip.compress(build_image.cpio(extra), 1, mtime=0))
    hanging = [("bin/alpine.real", program, (0, 0), (ROOT / "rootfs/bin/alpine").read_bytes()), ("bin/alpine", program, (0, 0), HANGING_ALPINE)]
    (DIR / "alpine-hang.gz").write_bytes(image + gzip.compress(build_image.cpio(extra + hanging), 1, mtime=0))
    extra += [("bin/storage.real", program, (0, 0), (ROOT / "rootfs/bin/storage").read_bytes()),
              ("bin/storage", program, (0, 0), CRASHING_STORAGE)]
    (DIR / "alpine-crash.gz").write_bytes(image + gzip.compress(build_image.cpio(extra), 1, mtime=0))


def crash_ramdisk(seconds):
    image = (ROOT / "build/maphone-ramdisk.cpio.gz").read_bytes()
    program = 0o100755
    extra = [("crash", program, (0, 0), CRASH), ("bin/storage", program, (0, 0), CRASHING_STORAGE.replace(b"sh /crash", b"sleep %d; sh /crash" % seconds)),
             ("bin/storage.real", program, (0, 0), (ROOT / "rootfs/bin/storage").read_bytes())]
    (ROOT / "build/crash-ramdisk.cpio.gz").write_bytes(image + gzip.compress(build_image.cpio(extra), mtime=0))


def start(name, ramdisk="alpine.gz", card=None):
    return Phone(name, "on", card, ramdisk=ramdisk, append=RECORD)


def state(phone, want, seconds=60):
    """Wait until "startup" is through, and check how it went with Alpine."""
    phone.ok(f"n=0; until [ -e /tmp/alpine ] || [ $n = {seconds} ]; do sleep 1; n=$((n + 1)); done", seconds + 10)
    said = phone.ok("cat /tmp/alpine")
    assert re.search(want, said), f"{phone.name}: {said!r}, not {want!r}; {phone.ok('dmesg | tail -20')}"
    return said


def installed(name, ramdisk="alpine.gz"):
    """A phone with Alpine on it, and running."""
    format_card(DIR / f"{name}.card")
    phone = start(name, ramdisk)
    state(phone, "not installed")
    phone.ok("alpine install /alpine.tar.gz", 120)
    phone.ok("alpine start; alpine status")
    # The packages of this test, from files. They must be signed like all others
    phone.ok("cp -r /repo /data/alpine/var/repo; echo /var/repo >/data/alpine/etc/apk/repositories; sync")
    return phone


def finish(phone):
    phone.ok("cd /; startup stop; e2fsck -f -n /dev/mmcblk0p24", 120)
    phone.kill()
    check_card(phone.card)
    commands, writes, _ = check_commands(phone.trace)
    return f"{commands} commands, {writes} writes"


def crashed(phone, seconds=150):
    """It panics and comes back by itself."""
    # In one go: on a busy laptop both may arrive together
    phone.read(rb"(?s)Kernel panic - not syncing: Out of memory: compulsory panic_on_oom is enabled.*"
               rb"(Files in /root|Everything here is in RAM)", seconds)


def test_install():
    """From nothing, and everything that must not work."""
    format_card(DIR / "install.card")
    phone = start("install")
    state(phone, "not installed")
    phone.fails("alpine run true")
    phone.ok("head -c 3000000 /alpine.tar.gz >/tmp/short; cp /alpine.tar.gz /tmp/wrong; echo x >>/tmp/wrong")
    for file in ("/tmp/short", "/tmp/wrong", "/tmp/nothing"):
        assert "not Alpine" in phone.fails(f"alpine install {file}")
        phone.ok("[ ! -e /data/alpine ] && [ ! -e /data/alpine.new ]")
    phone.ok("mkdir -p /data/alpine.new/junk; rm /tmp/short /tmp/wrong")  # the power went during an earlier try
    phone.ok("alpine install /alpine.tar.gz; [ ! -e /data/alpine.new ]", 120)
    assert "already" in phone.fails("alpine install /alpine.tar.gz")
    assert phone.ok("alpine start").strip() == "running"
    assert phone.ok("alpine run cat /etc/alpine-release").strip() == RELEASE["version"]
    # The same files at home, a /tmp of its own
    phone.ok("echo hello >/root/a; alpine run sh -c '[ $(cat /root/a) = hello ] && echo there >/root/b && echo x >/tmp/inside'")
    phone.ok("[ $(cat /root/b) = there ] && [ ! -e /tmp/inside ]")
    phone.ok("echo nameserver 192.0.2.1 >/etc/resolv.conf; alpine run grep 192.0.2.1 /etc/resolv.conf; : >/etc/resolv.conf")
    # Our programs from inside, with what they start outside of Alpine's group
    assert phone.ok("alpine run storage").startswith("ready")
    assert phone.ok("alpine run phone cat /proc/self/cgroup").strip() == "0::/"
    assert phone.ok("alpine run cat /proc/self/cgroup").strip() == "0::/alpine/main"
    assert phone.ok("cd /root; alpine run sh -c 'cd /root; phone pwd'").strip() == "/root"
    limit = int(phone.ok("cat /sys/fs/cgroup/alpine/memory.max"))
    assert 300 << 20 < limit < 400 << 20, limit
    assert "FAIL" not in phone.ok("/sandbox_test", 60)
    phone.ok("cp /sandbox_test /data/alpine/usr/bin/")
    assert "FAIL" not in phone.ok("alpine run sandbox_test", 60)
    # Nothing may be deleted while it is in use, and never what is only mounted there
    assert "in use" in phone.fails("alpine remove")
    phone.ok("alpine stop; ! grep alpine /proc/mounts; [ ! -e /sys/fs/cgroup/alpine ]; mount --bind /data/home /data/alpine/mnt")
    assert "still mounted" in phone.fails("alpine remove")
    phone.ok("umount /data/alpine/mnt; alpine remove; [ ! -e /data/alpine ]; [ $(cat /root/a) = hello ]")
    return finish(phone)


def test_packages():
    """apk with signed packages, services by OpenRC, and packages that are not as signed."""
    phone = installed("packages")
    phone.ok("alpine run apk add tree", 120)
    phone.ok("alpine run tree /etc/apk")
    phone.ok("alpine run apk add openrc", 120)
    phone.ok("alpine run apk audit --system")
    # A service like those in the packages
    phone.ok("printf '#!/sbin/openrc-run\\ncommand=/bin/sleep\\ncommand_args=9999\\ncommand_background=true\\n"
             "pidfile=/run/test.pid\\n' >/data/alpine/etc/init.d/test; chmod 755 /data/alpine/etc/init.d/test")
    phone.ok("alpine run rc-update add test default; alpine stop; alpine start; n=0; "
             "until [ -s /data/alpine/run/test.pid ] || [ $n = 60 ]; do sleep 1; n=$((n + 1)); done", 90)
    phone.ok("cat /data/alpine/run/phone/start.log; alpine run rc-service test status; grep -q sleep /proc/$(cat /data/alpine/run/test.pid)/cmdline")
    phone.ok("alpine stop; ! pgrep -f 'sleep 9999'")
    phone.ok("alpine start; alpine run apk del tree openrc", 60)
    # One byte of a package changed, and a package list without a signature
    phone.ok("cd /data/alpine/var/repo/armv7; printf x | dd of=$(ls tree*) bs=1 seek=20000 conv=notrunc; cd /")
    phone.fails("alpine run apk add tree")
    phone.fails("alpine run apk info -e tree")
    phone.ok("cd /data/alpine/var/repo/armv7; cp /repo/armv7/tree* .; zcat APKINDEX.tar.gz | gzip >x; mv x APKINDEX.tar.gz; cd /")
    phone.fails("alpine run apk add tree")
    return finish(phone)


def test_stopping():
    """In time whatever runs in it, and by every way to restart."""
    phone = installed("stopping")
    phone.ok("alpine run sh -c 'trap \"echo ended >/root/asked; exit\" TERM; while :; do sleep 0.1; done' &")
    phone.ok("sleep 1; alpine stop; [ $(cat /root/asked) = ended ]; ! dmesg | grep killed")
    phone.ok("alpine start; alpine run sh -c 'trap \"\" TERM HUP; while :; do sleep 1; done' &")
    began = time.monotonic()
    assert "killed" in phone.ok("sleep 1; alpine stop; ! grep alpine /proc/mounts; [ ! -e /sys/fs/cgroup/alpine ]")
    assert time.monotonic() - began < 12
    for how in ("reboot", "alpine run reboot", "alpine run /sbin/reboot", "alpine run sh -c 'trap \"\" TERM HUP; echo x >/open; exec 3>>/open; reboot'"):
        state(phone, "running") if how != "reboot" else phone.ok("alpine start")
        phone.restart(how)
        assert phone.ok("storage").startswith("ready")
        check = phone.ok("cat /tmp/storage.check")
        assert "clean" in check and "recover" not in check, f"{how}: {check}"
    state(phone, "running")
    # The storage can't go while Alpine is on it, so it takes Alpine with it, and both come back
    phone.ok("cd /; storage stop; ! grep /data /proc/mounts; startup start; alpine run true")
    return finish(phone)


def test_damage():
    """Missing, half installed or broken: our shell is there, and says what is wrong."""
    phone = installed("damage")
    for harm, want, repair in (
            ("rm $A/bin/busybox", "damaged", "cp /tmp/busybox $A/bin/"),
            ("mv $A/lib $A/lib2", "damaged", "mv $A/lib2 $A/lib"),
            ("echo x >$A/bin/busybox", "damaged", "cp /tmp/busybox $A/bin/"),
            # A shell that never ends, in an Alpine whose own "timeout" is no help either
            ("rm $A/bin/sh; printf '#!/bin/busybox yes\\n' >$A/bin/sh; chmod 755 $A/bin/sh; rm $A/usr/bin/timeout", "damaged",
             "rm $A/bin/sh; ln -s /bin/busybox $A/bin/sh"),
            ("rmdir $A/proc; echo x >$A/proc", "damaged", "rm $A/proc; mkdir $A/proc"),
            ("printf '#!/bin/sh\\nexit 1\\n' >$A/etc/maphone/start", "running", "true"),
            ("printf '#!/bin/sh\\ntrap \"\" TERM\\nsleep 9999\\n' >$A/etc/maphone/stop", "running", "rm $A/etc/maphone/stop"),
            ("mv $A $A.new", "not installed", "mv $A.new $A")):
        phone.ok("A=/data/alpine; cp $A/bin/busybox /tmp/busybox; alpine stop")
        phone.ok(harm)
        phone.restart("reboot")
        phone.ok("A=/data/alpine")
        state(phone, want)
        assert phone.ok("storage").startswith("ready")
        if want != "running":
            assert "Alpine doesn't run" in phone.fails("alpine run true")
            assert not phone.ok("grep alpine /proc/mounts; true")
        # The login over the cable has to work in each case
        assert "42" in phone.ok("(sleep 4; echo 'echo $((6*7))') | timeout 20 cable_shell 2>&1")
        if "busybox" in repair:
            phone.ok("tar xzf /alpine.tar.gz -C /tmp ./bin/busybox; cp /tmp/bin/busybox /tmp/busybox")
        phone.ok(f"alpine stop; {repair}; alpine start")
        state(phone, "running")
    # Its shell runs, but ends at once
    phone.ok("alpine stop; echo exit >/data/alpine/etc/profile; alpine start")
    said = phone.ok("(sleep 4; echo 'echo $((6*7))') | timeout 20 cable_shell 2>&1")
    assert "ended at once" in said and "42" in said, said
    return finish(phone)


def test_forgotten():
    """Somebody renames Alpine while it runs. Nothing may delete /root through what is mounted in there."""
    phone = installed("forgotten")
    phone.ok("echo precious >/root/file; mv /data/alpine /data/alpine.new")
    for command in ("alpine install /alpine.tar.gz", "alpine stop; alpine install /alpine.tar.gz", "alpine remove"):
        assert "still mounted" in phone.fails(command), command
        phone.ok("[ $(cat /root/file) = precious ] && [ $(cat /data/home/file) = precious ]")
    phone.restart("reboot")
    state(phone, "not installed")
    phone.ok("alpine install /alpine.tar.gz && alpine start && [ $(cat /root/file) = precious ]", 120)
    return finish(phone)


def test_hang():
    """Alpine hangs the start each time, and somebody restarts the phone each time. Forgiven once."""
    phone = installed("hang", "alpine-hang.gz")
    # Restarting soon after a good start is nothing special, however often
    for n in range(3):
        phone.restart("reboot")
        state(phone, "running")
    phone.ok("touch /root/hang")
    for n in range(2):
        phone.restart("reboot")
        phone.ok("sleep 3; [ ! -e /tmp/alpine ]; grep -q 'still starting' /tmp/startup")
    phone.restart("reboot")
    assert "ended while Alpine was starting" in phone.ok("sleep 6; startup")
    assert phone.ok("storage").startswith("ready")
    phone.ok("rm /root/hang")
    phone.restart("reboot")
    state(phone, "running")
    return finish(phone)


def test_shells():
    """A bad /root/.profile must not take the shell on the serial port away."""
    phone = installed("shells")
    phone.ok("echo 'echo LOCKED; while :; do sleep 1; done' >/root/.profile")
    phone.restart("reboot")
    state(phone, "running")
    phone.send("sleep 99")
    time.sleep(2)
    phone.qemu.stdin.write(b"\x03")  # Ctrl+C has to reach it
    assert "LOCKED" not in phone.ok("echo $PS1; [ $PWD = /root ]", 20)
    phone.ok("echo exit >/root/.profile; sync")
    # Alpine's shell ends at once, and ours comes instead
    assert "42" in phone.ok("(sleep 4; echo 'echo $((6*7))') | timeout 20 cable_shell 2>&1")
    phone.ok("rm /root/.profile")
    return finish(phone)


def test_no_record():
    """Without the memory for it, a start says that crashes go unnoticed."""
    format_card(DIR / "no_record.card")
    phone = Phone("no_record", "on", ramdisk="alpine.gz", append="maphone.reset=2")
    state(phone, "not installed")
    assert "be noticed" in phone.ok("sleep 1; startup") and "be noticed" in phone.ok("dmesg | grep startup:")
    assert "be noticed" in phone.ok(". /etc/profile")
    return finish(phone)


def test_crash_storage():
    """Crashes soon after userdata is mounted. Soon a start must follow that leaves it out and has a shell."""
    format_card(DIR / "crash_storage.card")
    phone = Phone("crash_storage", "on", ramdisk="alpine-crash.gz", append=RECORD + " loglevel=6")
    counts = []
    for n in range(2):
        # How often depends on how long after mounting it crashes, as the next stage has begun by then
        out = phone.read(rb"startup: storage and Alpine were left out: [^\n]*crashed", 300)
        counts.append(out.count(b"Kernel panic - not syncing"))
        assert 1 <= counts[-1] <= 4, counts
        assert "crashed" in phone.ok("startup; dmesg -n 1")
        assert "left out" in phone.ok(". /etc/profile") and "crashed" in phone.ok("storage")
        phone.ok("! grep /data /proc/mounts; [ -z \"$(cat /sys/bus/platform/devices/*.mmc/write_guard | grep 'writes: [1-9]')\" ]")
        if not n:
            phone.send("reboot")  # the next one is normal again, and crashes
    phone.kill()
    check_card(phone.card)
    return f"{counts} crashes before it was left out"


def test_crash_unknown():
    """The same, with a reason for the restart that says nothing about a crash."""
    format_card(DIR / "crash_unknown.card")
    phone = Phone("crash_unknown", "on", ramdisk="alpine-crash.gz", append=RECORD.replace("reset=2", "reset=8") + " loglevel=6")
    count = phone.read(rb"startup: storage and Alpine were left out: ", 400).count(b"Kernel panic - not syncing")
    assert 1 <= count <= 5, count
    phone.ok("startup; dmesg -n 1")
    phone.kill()
    return f"{count} crashes before it was left out"


def test_early():
    """Five starts in a row that end soon, and the reason doesn't say why. Alpine isn't to blame, nor is anything."""
    format_card(DIR / "early.card")
    phone = Phone("early", "on", ramdisk="alpine.gz", append=RECORD.replace("reset=2", "reset=8"))
    for n in range(5):
        state(phone, "not installed")
        phone.ok("sleep 1; startup | grep -q 'the storage: ready'")
        phone.reset()
    assert "last five starts" in phone.ok("sleep 6; startup") and "not started" in phone.ok("storage")
    phone.restart("reboot")
    state(phone, "not installed")
    return finish(phone)


def test_crash_alpine():
    """Crashes each time Alpine starts: files are there, Alpine is not."""
    phone = installed("crash_alpine")
    phone.ok("cp /crash /data/alpine/etc/maphone/crash; printf '#!/bin/sh\\nsleep 5\\n. /etc/maphone/crash\\n' >/data/alpine/etc/maphone/start; sync")
    phone.restart("reboot")
    for n in range(2):
        crashed(phone)
        assert "crashed while Alpine" in phone.ok("sleep 6; startup"), phone.ok("startup; dmesg | grep startup:")
        assert phone.ok("storage").startswith("ready") and "left out" in phone.ok("cat /tmp/startup")
        if not n:
            phone.restart("reboot")  # a normal one follows
        else:
            phone.reset()  # the watchdog, though Alpine was left out: then it was something else
            assert "without Alpine too" in phone.ok("sleep 6; startup") and "crashed" in phone.ok("storage")
    phone.ok("storage start; : >/data/alpine/etc/maphone/start; startup start")
    state(phone, "running")
    phone.restart("reboot")
    state(phone, "running")
    return finish(phone)


def test_crash_later():
    """Crashes soon after a start: nothing is left out until the third time in a row."""
    phone = installed("crash_later")
    phone.restart("reboot")
    for n in range(3):
        state(phone, "running")
        phone.ok("n=0; until grep -q everything /tmp/startup; do sleep 1; n=$((n + 1)); [ $n -lt 60 ] || break; done", 70)
        phone.reset()
    assert "last three starts" in phone.ok("sleep 6; startup")
    assert "crashed" in phone.ok("storage")
    phone.restart("reboot")
    state(phone, "running")
    return finish(phone)


def test_reset_apk():
    """The watchdog in the middle of installing packages."""
    phone = installed("reset_apk")
    for n in range(4):
        phone.send("alpine run sh -c 'while :; do apk add tree openrc; apk del tree openrc; done' >/dev/null 2>&1 &")
        phone.ok("echo maphone settled >/dev/pmsg0")  # or the third one in a row leaves Alpine out
        time.sleep(4 + 1.3 * n)
        phone.reset()
        state(phone, "running")
        said = phone.ok("alpine run apk fix 2>&1", 120)
        assert "rror" not in said, said
        phone.ok("alpine run apk add tree && alpine run tree /etc/apk && alpine run apk del tree", 120)
        assert not phone.ok("alpine run apk audit --system").strip()
    return finish(phone)


def main():
    if sys.argv[1:2] == ["--ramdisk"]:
        return crash_ramdisk(int(sys.argv[2]) if sys.argv[2:] else 0)
    tests = {name[5:]: f for name, f in globals().items() if name.startswith("test_") and callable(f)}
    wanted = sys.argv[1:] or list(tests)
    if set(wanted) - set(tests):
        sys.exit(f"{__doc__}\nTests: {' '.join(tests)}")
    shutil.rmtree(DIR, ignore_errors=True)
    DIR.mkdir(parents=True)
    add_tools()

    def one(name):
        began = time.monotonic()
        try:
            make_card(DIR / f"{name}.card")
            said, good = tests[name](), True
        except Exception as error:
            said, good = f"{type(error).__name__}: {error}", False
        print(f"{'OK  ' if good else 'FAIL'} {name}: {said} ({time.monotonic() - began:.0f} s)", flush=True)
        for phone in Phone.running:
            if phone.name == name:
                phone.kill()
        (DIR / f"{name}.card").unlink(missing_ok=True)
        return good

    with ThreadPoolExecutor(4) as pool:
        good = list(pool.map(one, wanted))
    print(f"{sum(good)} of {len(good)} passed")
    sys.exit(not all(good))


if __name__ == "__main__":
    main()
