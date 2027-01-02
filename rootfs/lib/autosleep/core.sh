# When to sleep, decided from what it is given and nothing else. See README.md.

is_number() { case $1 in "" | *[!0-9]* | ??????????????????*) return 1 ;; esac; }

# sent_count: reads /proc/net/snmp, and says how many packets went out on connections (TCP) and
# to somebody the phone wanted to reach (UDP). Answers to strangers are not in it: pings are
# neither, and for a connection that is refused the kernel counts an OutRsts too.
sent_count() {
	awk '$1 == "Tcp:" || $1 == "Udp:" {
		if (!($1 in seen)) { seen[$1] = 1; split("", at); for (i = 2; i <= NF; i++) at[$i] = i; next }
		if ($1 == "Tcp:") sum += $at["OutSegs"] - $at["OutRsts"]; else sum += $at["OutDatagrams"]
	}
	END { printf "%.0f\n", sum }'
}

# after_pause WAITED PAUSE SENT LIMIT DARK BATTERY SOUND SENT_NOW
# After a pause of PAUSE seconds. SENT is from the last time, SENT_NOW from sent_count.
# Answers in $waited, $pause, $sent and $action, which is "stay" or "sleep".
after_pause() {
	waited=$1 pause=$2 sent=0 action=stay
	traffic=0
	if is_number "$8"; then
		sent=${8#"${8%%[!0]*}"}		# the shell would take 010 for 8, and 08 for a mistake
		sent=${sent:-0}
		[ "$sent" -lt "$3" ] || traffic=$((sent - $3))
	fi
	if ! is_number "$4" || [ "$4" -eq 0 ] || [ "$5" = 0 ] || [ "$6" != Discharging ] ||
	   [ "$7" = active ] || [ $traffic -ge "$2" ]; then
		waited=0 pause=5
		return
	fi
	waited=$(($1 + $2))
	[ $waited -ge "$4" ] || return 0
	waited=0 action=sleep
}

# after_attempt PAUSE RESULT: answers in $pause. RESULT is "slept" or "failed".
# Attempts that fail get rarer, so that they don't wear out the battery.
after_attempt() {
	pause=5
	[ "$2" = failed ] || return 0
	pause=$(($1 * 2))
	[ $pause -le 320 ] || pause=320
}
