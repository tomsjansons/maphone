# When to sleep, decided from what it is given and nothing else. See README.md.

is_number() { case $1 in "" | *[!0-9]* | ??????????????????*) return 1 ;; esac; }

# after_pause WAITED PAUSE SENT LIMIT DARK BATTERY SOUND SENT_NOW
# After a pause of PAUSE seconds. SENT and SENT_NOW count packets sent over Wi-Fi.
# Answers in $waited, $pause, $sent and $action, which is "stay" or "sleep".
after_pause() {
	waited=$1 pause=$2 sent=0 action=stay
	traffic=0
	if is_number "$8"; then
		sent=$8
		[ "$8" -lt "$3" ] || traffic=$(($8 - $3))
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
