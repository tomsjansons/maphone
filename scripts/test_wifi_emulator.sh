#!/bin/sh
# Try the command "wifi" in QEMU, between two simulated Wi-Fi cards: one for the phone, one
# for an access point in a network namespace of its own. Also checks that the root shell on
# the USB cable can't be reached from the Wi-Fi. Several machines at once, a part of the
# tests in each, so it takes about a minute and a half.
#
# Usage: scripts/test_wifi_emulator.sh [PART...], all of them without a word: join again
# sleeping awake safe hiding wpathree
#
# Before: scripts/build_wpa.sh, scripts/build_image.py, scripts/build_kernel.sh emulator-wifi,
# and scripts/test_alpine_emulator.py or install_alpine.py, which download Alpine
set -eu
cd "$(dirname "$0")/.."
parts=${*:-join again sleeping awake safe hiding wpathree}
work=build/k/emulator-wifi
rm -rf $work; mkdir -p $work/root/test
alpine=https://dl-cdn.alpinelinux.org/alpine/v3.23/main/armv7
while read -r sha file; do
	[ -e "build/wpa/$file" ] || curl -sSfL -o "build/wpa/$file" "$alpine/$file"
	echo "$sha  build/wpa/$file" | sha256sum -c --quiet
	tar xzf "build/wpa/$file" -C $work/root 2>/dev/null
done <<'END'
df1802d48f8a9b2f6169bd820f3e9d6e2cae73e0e81db89f4b66398f72919630 iw-6.17-r0.apk
72759b398e976ed162f58eb29762d9bbd1f239d2dba900034835ef0f511899e8 libnl3-3.11.0-r0.apk
END
rm -rf $work/root/usr/share $work/root/.[A-Z]*
cp build/wpa/access_point $work/root/test/
cp "build/$(sed -n 's/^url=.*\///p' rootfs/lib/alpine/release)" $work/root/test/alpine.tar.gz	# from test_alpine_emulator.py
# The login as /init starts it
grep -o 'usb_login usb0 [^"]*' rootfs/init >$work/root/test/login

cat >$work/root/test/common <<'END'
name="It's a \"test\" & café"
password="secret \"\$words\" 'here\\"
at() { cut -d. -f1 /proc/uptime; }
pass() { echo "PASS $* [$(at)]"; }
miss() { echo "FAIL $* [$(at)]"; }
check() { what=$1; shift; if "$@" >/tmp/out 2>&1; then pass "$what"; else miss "$what"; tail -5 /tmp/out; fi; }
refuse() { what=$1; shift; if "$@" >/tmp/out 2>&1; then miss "$what"; tail -5 /tmp/out; else pass "$what"; fi; }
machine() { # a network namespace
	unshare -n sleep 9999 &
	sleep 0.3
	echo $! >/tmp/$1.pid
}
on() { where=/tmp/$1.pid; shift; nsenter -t "$(cat $where)" -n "$@"; }
access_point() { # KEY_MGMT PMF [HIDDEN]
	cat >/tmp/ap.conf <<-AP
	ctrl_interface=/tmp/ap-control
	sae_pwe=2
	network={
	ssid=$(printf %s "$name" | od -An -v -tx1 | tr -d ' \n')
	mode=2
	frequency=2437
	proto=RSN
	pairwise=CCMP
	key_mgmt=$1
	ieee80211w=$2
	ignore_broadcast_ssid=${3:-0}
	psk="$password"
	}
	AP
	on ap /test/access_point -B -q -i wlan1 -D nl80211 -c /tmp/ap.conf -P /tmp/ap-wpa.pid
}
stop_access_point() { kill "$(cat /tmp/ap-wpa.pid)"; }
join() { printf '%s\n%s\n' "$1" "$2" | wifi join; }
# Seconds until connected
reconnected() {
	start=$(cut -d. -f1 /proc/uptime)
	for i in $(seq 200); do
		if on ap ping -c 1 -W 1 192.168.77.1 >/dev/null 2>&1 && ping -c 1 -W 1 192.168.77.1 >/dev/null 2>&1; then
			echo "($(($(cut -d. -f1 /proc/uptime) - start)) s)"; return
		fi
		sleep 0.5
	done
	return 1
}
try_login() { # MACHINE ADDRESS
	(sleep 1; echo 'echo $((6*7))'; sleep 1) | on $1 nc -w 3 $2 23 | grep -q 42
}
strays() { ps | grep -E 'wpa_|udhcpc|[w]ifi ' | grep -v grep; }

machine ap; machine laptop
iw dev | grep -E 'phy|Interface'
iw phy phy1 set netns "$(cat /tmp/ap.pid)"
on ap ip link set lo up
on ap ip link set wlan1 up
on ap ip addr add 192.168.77.1/24 dev wlan1
on ap ip addr add 10.213.77.2/30 dev wlan1
mkdir -p /tmp/www; head -c 3000000 /dev/urandom >/tmp/www/file
on ap httpd -p 192.168.77.1:80 -h /tmp/www
cat >/tmp/dhcpd.conf <<-D
start 192.168.77.50
end 192.168.77.50
interface wlan1
lease_file /tmp/leases
option subnet 255.255.255.0
option router 192.168.77.1
option dns 192.168.77.1
D
: >/tmp/leases
on ap udhcpd -f /tmp/dhcpd.conf >/dev/null 2>&1 &
echo "test.example 192.168.77.1" >/tmp/dnsd.conf
on ap dnsd -i 192.168.77.1 -c /tmp/dnsd.conf -d

# The USB cable, with the laptop at the other end
ip link add usb0 type veth	# BusyBox calls the other end veth0
ip link set veth0 netns "$(cat /tmp/laptop.pid)"
ip addr add 10.213.77.1/30 dev usb0; ip link set usb0 up
on laptop ip addr add 10.213.77.2/30 dev veth0
on laptop ip link set veth0 up
$(cat /test/login) >/dev/null 2>&1 &

END

cat >$work/root/test/join <<'END'
check "off at start" test "$(wifi status)" = off
access_point WPA-PSK 0
sleep 2
wifi scan >/tmp/scan
cat /tmp/scan
check "scan finds it, as WPA2" grep -q 'channel  6  WPA2 .*a .*test' /tmp/scan
check "off again after the scan" test "$(cat /sys/class/net/wlan0/flags)" = 0x1002
refuse "wrong password" join "$name" "not the password"
check "  and off after it" test "$(wifi status)" = off
check "join WPA2" join "$name" "$password"
wifi status
check "ping" ping -c 2 -W 2 192.168.77.1
# BusyBox's server refuses to look for IPv6 addresses, which wget wants too
check "name lookup" nslookup -type=a test.example
check "download" wget -q -O /tmp/file http://192.168.77.1/file
check "  and nothing broken" cmp /tmp/file /tmp/www/file
check "login readable only by root" test "$(stat -c %a /tmp/wifi/config)" = 600
refuse "password in a command line" grep -l 'words' /proc/[0-9]*/cmdline
refuse "password in an environment" grep -l 'words' /proc/[0-9]*/environ
refuse "password in the kernel log" sh -c 'dmesg | grep words'

echo "== finished"
END

cat >$work/root/test/again <<'END'
access_point WPA-PSK 0
check "join" join "$name" "$password"
stop_access_point; sleep 4
check "notices the loss" sh -c 'wifi status | grep -q "not connected"'
access_point WPA-PSK 0
t=$(reconnected) && pass "connects again by itself $t" || miss "connects again by itself"
kill -9 "$(cat /tmp/wifi/pid)"; sleep 1; kill "$(cat /tmp/wifi/sleep.pid)"; sleep 1
t=$(reconnected) && pass "also after the supplicant died $t" || miss "also after the supplicant died"
ip link set wlan0 down; sleep 1; kill "$(cat /tmp/wifi/sleep.pid)"
t=$(reconnected) && pass "also after the card went down $t" || miss "also after the card went down"
wifi off; sleep 1
strays
check "off: nothing left running" test -z "$(strays)"
check "off: no login left" test ! -e /tmp/wifi
check "off: card down" test "$(cat /sys/class/net/wlan0/flags)" = 0x1002

echo "== finished"
END
cat >$work/root/test/sleeping <<'END'
access_point WPA-PSK 0
check "join" join "$name" "$password"
wifi pause
check "pause: card down, login kept" sh -c '[ "$(cat /sys/class/net/wlan0/flags)" = 0x1002 ] && [ -s /tmp/wifi/config ]'
sleep 3; wifi resume
t=$(reconnected) && pass "connects again after a pause $t" || miss "connects again after a pause"
check "suspend sleeps and wakes" suspend 3
check "  and Wi-Fi goes on" sh -c '[ ! -e /tmp/wifi/paused ]'
# The access point is in the same machine, so Linux switched it off as well
stop_access_point; sleep 1; access_point WPA-PSK 0
t=$(reconnected) && pass "connects again after sleeping $t" || miss "connects again after sleeping"
echo +3 >/sys/class/rtc/rtc0/wakealarm
check "sleeps with the radio on too" sh -c "echo freeze >/sys/power/state"
stop_access_point; sleep 1; access_point WPA-PSK 0
t=$(reconnected) && pass "connects again after that $t" || miss "connects again after that"
echo "== finished"
END

# A made-up screen and battery, and a "suspend" that only writes down the time
cat >$work/root/test/awake <<'END'
access_point WPA-PSK 0
check "join" join "$name" "$password"
mkdir /tmp/sys; mount -t sysfs sysfs /tmp/sys; mount -t tmpfs tmpfs /sys/class
for class in /tmp/sys/class/*; do ln -s $class /sys/class/; done
rm -f /sys/class/backlight /sys/class/power_supply
mkdir -p /sys/class/backlight/backlight /sys/class/power_supply/battery
light=/sys/class/backlight/backlight/bl_power
echo 4 >$light; echo Discharging >/sys/class/power_supply/battery/status
printf '#!/bin/sh\ncut -d. -f1 /proc/uptime >>/tmp/slept\n' >/tmp/suspend; chmod +x /tmp/suspend
mount --bind /tmp/suspend /bin/suspend
echo 10 >/etc/autosleep
count() { if [ -e /tmp/slept ]; then wc -l </tmp/slept; else echo 0; fi; }
autosleep & sleep 17
check "sleeps when nothing happens" test "$(count)" = 1
rm -f /tmp/slept
phone=$(cat /tmp/wifi/address)
# Somebody else pings it and tries to connect, ten times a second
on ap ping -c 60 -i 0.2 "$phone" >/dev/null &
on ap sh -c "for i in \$(seq 60); do nc -w 1 $phone 81; sleep 0.2; done" >/dev/null 2>&1 </dev/null &
sleep 14
check "sleeps although others knock" test "$(count)" -ge 1
# A slow download
on ap nc -l -p 5000 -e sh -c 'for i in $(seq 125); do echo part; sleep 0.2; done' &
sleep 1; nc 192.168.77.1 5000 </dev/null >/tmp/slow &
# From the first whole round of autosleep with traffic in it
sleep 7; rm -f /tmp/slept; sleep 16
check "stays awake with a download" test "$(count)" = 0
check "  which really runs" test "$(wc -l </tmp/slow)" -gt 50
wait $!; sleep 17
check "  and sleeps after it" test "$(count)" = 1
echo 0 >$light; rm -f /tmp/slept; sleep 12
check "  but not with the screen on" test "$(count)" = 0
echo "== finished"
END

cat >$work/root/test/safe <<'END'
access_point WPA-PSK 0
check "join" join "$name" "$password"
listening() { cat /proc/net/tcp /proc/net/udp | awk '$4 == "0A" || $4 == "07" { print $2 }'; }
echo "== what listens"; listening
check "cable: login answers" try_login laptop 10.213.77.1
# From here on with Alpine, in a disk in memory: the login leads there, and nothing else changes
mke2fs -q -t ext4 /dev/ram0 && mkdir -p /data && mount -t ext4 /dev/ram0 /data && mkdir /data/home
check "Alpine: installed and started" sh -c "alpine install /test/alpine.tar.gz && alpine start"
check "cable: the login is one in Alpine" sh -c "(sleep 2; echo cat /etc/alpine-release; sleep 2) | nsenter -t $(cat /tmp/laptop.pid) -n nc -w 5 10.213.77.1 23 | grep -q ^3[.]"
check "Alpine: has the name server of the Wi-Fi" alpine run nslookup -type=a test.example
check "Alpine: download" alpine run wget -q -O /tmp/file http://192.168.77.1/file
check "nothing listens but the login, on the cable" test "$(listening)" = "014DD50A:0017"
phone=$(cat /tmp/wifi/address)
on ap ip route add 10.213.77.1/32 dev wlan1 2>/dev/null
mac=$(cat /sys/class/net/wlan0/address)
nc -l -p 99 -e echo hello & sleep 0.3
check "Wi-Fi: this test would see an open port" sh -c "echo | nsenter -t $(cat /tmp/ap.pid) -n nc -w 3 $phone 99 | grep -q hello"
refuse "Wi-Fi: login at the phone's address" try_login ap "$phone"
refuse "Wi-Fi: ARP for the cable's address" on ap arping -c 2 -w 3 -I wlan1 10.213.77.1
refuse "Wi-Fi: login at the cable's address" try_login ap 10.213.77.1
on ap arp -i wlan1 -s 10.213.77.1 "$mac"
refuse "  also when the address is known" try_login ap 10.213.77.1
on ap ip addr del 10.213.77.2/30 dev wlan1
on ap ip route replace 10.213.77.1/32 dev wlan1
on ap arp -i wlan1 -s 10.213.77.1 "$mac"
ordinary() { on ap sh -c "echo | nc -w 3 10.213.77.1 99 | grep -q hello"; }
nc -l -p 99 -e echo hello & sleep 0.3
refuse "  nor an ordinary server" ordinary
refuse "  also from a proper sender" try_login ap 10.213.77.1
ip rule del pref 5
check "  (that server would answer without the rule in /init)" ordinary
refuse "  but the login still not, so usb_login holds by itself" try_login ap 10.213.77.1
check "  (ARP would answer without arp_ignore)" sh -c "echo 0 >/proc/sys/net/ipv4/conf/wlan0/arp_ignore; nsenter -t $(cat /tmp/ap.pid) -n arping -c 2 -w 3 -I wlan1 10.213.77.1"
refuse "  also without the check of senders" try_login ap 10.213.77.1
echo 1 >/proc/sys/net/ipv4/conf/wlan0/rp_filter
open=$(on ap sh -c "for p in \$(seq 1 1100) 2323 4444 5000 5555 8000 8080; do nc -z -w 1 $phone \$p 2>/dev/null && echo \$p; done")
check "Wi-Fi: no open TCP port" test -z "$open"

echo "== finished"
END
# On its own, as Linux remembers an access point's name for half a minute
cat >$work/root/test/hiding <<'END'
access_point WPA-PSK 0 1; sleep 2
# Three tries: on a busy laptop the access point takes longer than that to begin
check "scan shows a hidden network" sh -c 'for try in 1 2 3; do wifi scan | grep -q "(hidden)" && exit; done; exit 1'
refuse "a hidden one is not called by name unasked" join "$name" "$password"
wifi off
check "join hidden" sh -c 'printf "%s\n%s\n" "$0" "$1" | wifi join hidden' "$name" "$password"
wifi off
echo "== finished"
END

cat >$work/root/test/wpathree <<'END'
access_point SAE 2; sleep 2
check "scan says WPA3" sh -c 'wifi scan | grep -q "WPA3 .*test"'
check "join WPA3" join "$name" "$password"
check "ping" ping -c 2 -W 2 192.168.77.1
wifi off
echo "== finished"
END
mkdir -p $work/root/etc
cat >$work/root/test/run <<'END'
part=$(sed 's/.*wifi.test=\([a-z]*\).*/\1/' /proc/cmdline)
. /test/common
. /test/$part
reboot -f
END
{ cat rootfs/etc/inittab; echo "::once:/bin/sh -c 'sh /test/run >/dev/ttyAMA0 2>&1'"; } >$work/root/etc/inittab
(cd $work/root && find . | sort | cpio -o -H newc --quiet -R 0:0) | gzip >$work/test.cpio.gz
cat build/maphone-ramdisk.cpio.gz $work/test.cpio.gz >$work/ramdisk

docker run --rm -v "$PWD/build:/b:ro" -v "$PWD/$work:/out" maphone-kbuild sh -c '
	for part in '"$parts"'; do
		timeout 300 qemu-system-arm -M virt -cpu cortex-a7 -m 512 -nographic -no-reboot -net none \
			-kernel /b/k/out-emulator-wifi/arch/arm/boot/zImage -initrd /out/ramdisk \
			-append "console=ttyAMA0 panic=1 maphone.tty=null loglevel=4 wifi.test=$part" \
			</dev/null >/out/$part.log 2>&1 &
	done
	wait'
ok=1
for part in $parts; do
	echo "=== $part"
	tr -d '\r' <$work/$part.log | grep -av '^$'
	grep -q "== finished" $work/$part.log && ! grep -q "^FAIL" $work/$part.log || ok=
done
[ -n "$ok" ] && echo "OK: all passed" || { echo "FAIL"; exit 1; }
