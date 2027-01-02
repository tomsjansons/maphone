# What to leave out of this start, decided from what it is given and nothing else. See README.md.

# last_start: reads the record of the start before this one, and says "STAGE CRASHES UNFINISHED EARLY ASKED",
# for decide. STAGE is how far it got, or "none" if the record says nothing. Damaged lines are ignored.
last_start() {
	LC_ALL=C	# or the shell takes a damaged letter for the end of the line
	stage=none crashes=0 unfinished=0 early=0 asked=0
	# A last line without its end was cut off, and "read" fails for it
	while IFS= read -r line; do
		case $line in
		"maphone start "[0-9]" "[01]" "[0-9])
			stage=start asked=0 early=${line##* } line=${line% *}
			unfinished=${line##* } line=${line% *}
			crashes=${line##* }
			;;
		"maphone asked") asked=1 ;;
		"maphone storage" | "maphone alpine" | "maphone up" | "maphone settled" | "maphone reduced" | "maphone bare" | "maphone clean")
			stage=${line#* } ;;
		esac
	done
	echo "$stage $crashes $unfinished $early $asked"
}

# was_crash WHY: whether the preloader's reason for the restart means one. It is a set of flags in hex,
# see docs/device.md: the watchdog in its different ways, or our own software, as after a panic.
# Not heat, and not a long press on Power.
was_crash() {
	case $1 in "" | *[!0-9a-f]* | ?????????*) return 1 ;; esac
	[ $((0x$1 & 0x57)) != 0 ]
}

# decide STAGE CRASHES UNFINISHED EARLY ASKED WHY
# ASKED is 1 if somebody restarted the phone before that start was through, maybe as it hung.
# Answers in $storage and $alpine, "yes" or "no", and in $because. And for the next record:
#   $crashes      how many there were in a row soon after a start
#   $unfinished   1 if the last start ended early without a crash, which is forgiven once
#   $early        how many starts in a row ended before they had settled, for whatever reason
decide() {
	LC_ALL=C
	storage=yes alpine=yes crashes=0 unfinished=0 early=0 because=
	case $1 in start | storage | alpine | up | reduced) ;; *) return 0 ;; esac
	early=$(($4 + 1))
	if [ $early -ge 5 ]; then
		# In case the reason doesn't say that they were crashes
		storage=no alpine=no early=0 because="the last five starts all ended within minutes"
		return 0
	fi
	if [ "$5" = 0 ] && was_crash "$6"; then ended=crashed; else ended=ended; fi
	case $1 in
	start | storage | alpine)
		if [ $ended != crashed ] && [ "$3" = 0 ]; then unfinished=1; return 0; fi
		alpine=no because="the last start $ended while Alpine was starting"
		[ "$1" != alpine ] || return 0
		storage=no because="the last start $ended while the storage was starting"
		;;
	reduced)	# without Alpine, so that wasn't it
		[ $ended = crashed ] || return 0
		storage=no alpine=no because="the last start crashed without Alpine too"
		;;
	up)
		[ $ended = crashed ] || return 0
		crashes=$(($2 + 1))
		[ $crashes -ge 3 ] || return 0
		storage=no alpine=no crashes=0 because="the last three starts all crashed within minutes"
		;;
	esac
}
