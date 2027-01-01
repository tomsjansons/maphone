# The thinking part of the command "wifi": text in, text out. See README.md.

# hex TEXT
hex() { printf %s "$1" | od -An -v -tx1 | tr -d ' \n'; }

# login_problem NAME PASSWORD: says what is wrong with them, or nothing
login_problem() {
	LC_ALL=C
	if [ -z "$1" ] || [ ${#1} -gt 32 ]; then
		echo "a name has 1 to 32 letters"
	elif [ -n "$2" ] && { [ ${#2} -lt 8 ] || [ ${#2} -gt 63 ]; }; then
		echo "a password has 8 to 63 letters"
	else
		case $2 in *[[:cntrl:]]*) echo "a password can't have tabs or other control characters" ;; esac
	fi
}

# settings DIR: for the supplicant without a network. Seldom looks for a lost network
# after a while, to save the battery.
settings() {
	echo "ctrl_interface=$1/control"
	echo "autoscan=exponential:2:120"
	echo "sae_pwe=2"
}

# network NAME PASSWORD [hidden]: for the supplicant, from a login without a problem
network() {
	echo "network={"
	echo "ssid=$(hex "$1")"
	[ "$3" != hidden ] || echo "scan_ssid=1"
	if [ -n "$2" ]; then
		echo "key_mgmt=WPA-PSK WPA-PSK-SHA256 SAE"
		echo "ieee80211w=1"
		echo "pairwise=CCMP"
		echo "group=CCMP TKIP"
		printf 'psk="%s"\n' "$2"
	else
		echo "key_mgmt=NONE"
	fi
	echo "}"
}

# scan_list: turns the supplicant's list of networks into ours, strongest first
scan_list() {
	awk -F '\t' 'NR > 1 {
		channel = $2 == 2484 ? 14 : ($2 - 2407) / 5
		lock = $4 ~ /SAE/ ? ($4 ~ /PSK/ ? "WPA2/3" : "WPA3") : $4 ~ /WPA2-PSK/ ? "WPA2" : \
		       $4 ~ /WPA/ ? "other" : $4 ~ /WEP/ ? "WEP" : "open"
		printf "%4d dBm  channel %2d  %-6s  %s\n", $3, channel, lock, $5 == "" ? "(hidden)" : $5
	}' | sort -rn
}
