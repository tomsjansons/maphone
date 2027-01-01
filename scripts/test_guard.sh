#!/bin/sh
# Test the storage driver's write guard on the laptop, with src/test_guard.c.
# Then break the guard in many ways, one at a time: the test must notice each.
# Takes about 20 seconds. Needs gcc and build/linux.
set -eu
cd "$(dirname "$0")/.."
guard=$PWD/build/linux/drivers/mmc/host/mtk-sd-guard.h
dir=build/guard-test
rm -rf "$dir"; mkdir -p "$dir"
build() { gcc -O2 -Wall -Wextra -Wno-missing-field-initializers -DGUARD="\"$1\"" -o "$2" src/test_guard.c; }

build "$guard" "$dir/good"
# Four different random streams at once
pids=
for n in 1 2 3 4; do "$dir/good" 15000000 $((n * 7919)) >"$dir/good$n.log" & pids="$pids $!"; done
for pid in $pids; do wait "$pid" || { cat "$dir"/good*.log; echo "FAIL: the guard"; exit 1; }; done
tail -qn1 "$dir"/good*.log

# One change per line, as sed would make it
cat >"$dir/changes" <<'IN'
s/5718016u/5718015u/
s/5718016u/5718017u/
s/30452736u/30452737u/
s/30452736u/30452735u/
s/30535680u/30535681u/
s/first >= GUARD_FIRST/first > GUARD_FIRST/
s/first >= GUARD_FIRST \&\& //
s/first < GUARD_END \&\&/1 \&\&/
s/blocks <= GUARD_END - first/first + blocks <= GUARD_END/
s/blocks <= GUARD_END - first/blocks <= GUARD_END - first + 1/
s/return g->enabled \&\& /return /
s/g->table_ok \&\& //
s/g->sector_addresses \&\& g->user_area/g->user_area/
s/g->sector_addresses \&\& g->user_area/g->sector_addresses/
s/(partition_config \& 7) == 0/(partition_config \& 3) == 0/
s/ \&\& sectors == GUARD_CARD_SECTORS//
s/(ocr >> 30) == 3/(ocr >> 31) == 1/
s/(ocr >> 30) == 3/(ocr >> 30) \& 1/
s/opcode == 0 || opcode == 1 || opcode == 5/opcode == 1/
s/case 175:/case 179: case 175:/
s/case 175:/case 33: case 175:/
s/case 175:/case 32: case 175:/
s/case 175:/case 171: case 175:/
s/case 175:/case 162: case 175:/
s/return value == 1;/return true;/
s/value <= 2/value <= 3/
s/arg != (3u << 24 | (arg \& 0xff0000) | value << 8 | 1)/(arg >> 24 \& 3) != 3/
s/arg != (3u << 24 | (arg \& 0xff0000) | value << 8 | 1)/(arg \& 1) != 1/
s/c->read \&\& c->write/0/
s/c->blksz != 512 || //
s/|| !c->blocks)/)/
s/!data \&\& c->arg == 0;/!data;/
s/case 7:		/case 7: case 28:/
s/case 7:		/case 7: case 38:/
s/case 7:		/case 7: case 42:/
s/case 18:	/case 18: case 56:/
s/case 18:	/case 18: case 30:/
s/0x5fff0000/0x1fff0000/
s/0x5fff0000/0x5eff0000/
s/return c->write \&\& c->blocks == 1 \&\&/return c->write \&\&/
s/c->blocks <= 0xffff \&\& //
s/if (cmd->opcode == 23)/if (0)/
s/if (multi \&\& !sbc \&\& !stop)/if (0)/
s/if (cmd->opcode == 25 \&\& !sbc)/if (0)/
s/if (!multi \&\& (sbc || stop))/if (0)/
s/sbc->opcode != 23 || //
s/(sbc->arg \& 0xffff) != cmd->blocks/0/
s/stop->opcode != 12 || //
s/|| !msdc_guard_command_ok(g, stop))/)/
s/!data \&\& !(c->arg \& 0xffff)/!data/
s/c.write = (rawcmd >> 13) \& 1;/c.write = c.opcode == 24;/
s/c.blksz = (rawcmd >> 16) \& 0xfff/c.blksz = 512/
s/kind == 1 \&\& blk_num != 1/0/
s/(rawcmd \& 0xd0008440)/(0)/
s/kind == 3 || (!kind/(!kind/
IN
# Runs one: broken N CHANGE. Says something only if the test didn't notice.
cat >"$dir/broken.sh" <<'IN'
n=$1; change=$2; guard=$3; dir=$4
sed "$change" "$guard" >"$dir/$n.h"
if cmp -s "$guard" "$dir/$n.h"; then echo "changes nothing: $change"; exit 0; fi
gcc -O1 -w -DGUARD="\"$PWD/$dir/$n.h\"" -o "$dir/$n" src/test_guard.c || { echo "does not compile: $change"; exit 0; }
! "$dir/$n" 5000000 1 hasty >/dev/null || echo "not noticed: $change"
rm -f "$dir/$n" "$dir/$n.h"
IN
jobs=$(($(nproc) / 2)); [ "$jobs" -ge 1 ] || jobs=1
n=0
while IFS= read -r change; do
	n=$((n + 1)); printf '%s\0%s\0' "$n" "$change"
done <"$dir/changes" | xargs -0 -n2 -P"$jobs" sh -c 'sh "$1/broken.sh" "$2" "$3" "$0" "$1"' "$guard" "$dir" >"$dir/missed"
if [ -s "$dir/missed" ]; then cat "$dir/missed"; echo "FAIL: the test itself"; exit 1; fi
echo "OK: the guard passes, and $(grep -c . "$dir/changes") broken ones are noticed"
