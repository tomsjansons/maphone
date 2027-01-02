# What to leave out of this start, decided from what it is given and nothing else. See README.md.

# last_start: reads the record of the start before this one, and says "STAGE CRASHES UNFINISHED".
# STAGE is how far it got, or "none" if the record says nothing. Damaged lines are ignored.
last_start() {
	LC_ALL=C	# or the shell takes a damaged letter for the end of the line
	stage=none crashes=0 unfinished=0
	# A last line without its end was cut off, and "read" fails for it
	while IFS= read -r line; do
		case $line in
		"maphone start "[0-9]" "[01])
			stage=start unfinished=${line##* }
			crashes=${line% *} crashes=${crashes##* }
			;;
		"maphone storage" | "maphone alpine" | "maphone up" | "maphone settled" | "maphone reduced" | "maphone bare" | "maphone clean")
			stage=${line#* } ;;
		esac
	done
	echo "$stage $crashes $unfinished"
}

# decide STAGE CRASHES UNFINISHED WHY
# WHY is the bootloader's reason for the restart: 1 the watchdog, 2 our own software, a panic too.
# Anything else, such as a long press on Power, is not a crash.
# Answers in $storage and $alpine, "yes" or "no", and in $because. And for the next record in
# $crashes, how many there were in a row soon after a start, and in $unfinished: 1 if the last
# start ended early without a crash, which is forgiven once.
decide() {
	LC_ALL=C
	storage=yes alpine=yes crashes=0 unfinished=0 because=
	case $4 in 1 | 2) ended=crashed ;; *) ended=ended ;; esac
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
