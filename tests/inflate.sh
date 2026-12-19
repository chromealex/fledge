#!/bin/bash
# The decompressor std/inflate.c: hand-made streams, checksums, a short differential fuzz run against zlib with and
# without sanitizers and vector code, and the same streams through the reference decoder and the module inflate.
# Usage: tests/inflate.sh [path to fledge]; INFLATE_FUZZ=600 fuzzes for 600 seconds per build instead of 5
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
cd "$(dirname "$0")/.." || exit 1
. tests/lib/skip.sh
root=$PWD; secs=${INFLATE_FUZZ:-5}; seed=${INFLATE_SEED:-$$}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cc=$(command -v clang || command -v gcc || command -v cc)
case "$(uname)" in MINGW* | MSYS*) cc=$(command -v gcc) ;; esac # clang there builds for MSVC
build() { "$cc" -DINFLATE_C="\"$(cygpath -m "$root" 2>/dev/null || echo "$root")/std/inflate.c\"" tests/inflate/check.c "$@" > "$tmp/log" 2>&1; }
zlib=-lz
cc_takes "$cc" -lz || { zlib=-DNO_ZLIB; echo "SKIP inflate against zlib: no zlib"; }
n=0
for flags in "-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all" "-O3" "-O3 -DFI_PORTABLE -DFI_LITS=1"; do
	case "$flags" in *sanitize*) cc_takes "$cc" -fsanitize=address,undefined || { echo "SKIP inflate sanitizers: $cc has no ASan here"; continue; } ;; esac
	if ! build $flags -o "$tmp/check" $zlib; then
		fail "build $flags: $(head -c 600 "$tmp/log")"; continue
	fi
	n=$((n + 1))
	"$tmp/check" cases tests/inflate/cases.txt || fail "cases ($flags)"
	[ $zlib = -lz ] || continue
	"$tmp/check" sums || fail "sums ($flags)"
	(cd "$tmp" && ./check fuzz "$secs" $((seed + n))) || fail "fuzz ($flags), seed $((seed + n))"
done
if [ $zlib = -lz ]; then
	mkdir "$tmp/corpus"
	"$tmp/check" corpus "$tmp/corpus" 1500 "$seed" > "$tmp/log" || fail "corpus: $(tail -3 "$tmp/log")"
	"$fledge" run tests/inflate/compare.fdg "$tmp/corpus" 1500 || fail "compare, seed $seed"
fi
exit $bad
