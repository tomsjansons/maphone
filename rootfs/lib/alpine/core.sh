# The thinking part of the command "alpine": text in, text out. See README.md.

# mounts_below FOLDER: reads /proc/mounts, and says what is mounted on and below FOLDER, the last
# one first. Names stay as they are there, with \040 for a space.
mounts_below() {
	awk -v folder="$1" '$2 == folder || index($2, folder "/") == 1 { name[++n] = $2 }
		END { while (n) print name[n--] }'
}

# memory_limit KILOBYTES: how many bytes everything in Alpine may use together. Leaves 128 MB for
# our own system, or half if there is little.
memory_limit() {
	if [ "$1" -gt 262144 ]; then echo "$((($1 - 131072) / 4))"; else echo "$(($1 / 8))"; fi |
		awk '{ printf "%.0f\n", $1 * 4096 }'	# larger than the shell of a 32-bit system may count
}
