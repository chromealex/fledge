#!/bin/bash
# The compressor std/lib/deflate.c: a short fuzz run with and without sanitizers (zlib and std/inflate.c must both give
# every input back), the same bytes on every system, sizes against zlib, and zip.compress read by gzip.
# Usage: tests/deflate.sh [path to fledge]; DEFLATE_FUZZ=600 fuzzes for 600 seconds per build instead of 5
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
cd "$(dirname "$0")/.." || exit 1
. tests/lib/skip.sh
secs=${DEFLATE_FUZZ:-5}; seed=${DEFLATE_SEED:-$$}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cc=$(command -v clang || command -v gcc || command -v cc)
case "$(uname)" in MINGW* | MSYS*) cc=$(command -v gcc) ;; esac # clang there builds for MSVC
zlib=-lz
cc_takes "$cc" -lz || { zlib=-DNO_ZLIB; echo "SKIP deflate against zlib: no zlib"; }
n=0
for flags in "-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all" "-O2"; do
	case "$flags" in *sanitize*) cc_takes "$cc" -fsanitize=address,undefined || { echo "SKIP deflate sanitizers: $cc has no ASan here"; continue; } ;; esac
	"$cc" $flags -Istd/lib tests/deflate/check.c std/lib/deflate.c std/inflate.c -o "$tmp/check" $zlib > "$tmp/log" 2>&1 || { fail "build $flags: $(head -c 600 "$tmp/log")"; continue; }
	n=$((n + 1))
	(cd "$tmp" && ./check fuzz "$secs" $((seed + n))) || fail "fuzz ($flags), seed $((seed + n))"
	# a new number here is right only when the compressor was changed on purpose
	sum=$("$tmp/check" sum | tr -d '\r')
	[ "$sum" = "eed20bc8 316633" ] || fail "the output has changed, or differs on this system ($flags): $sum"
done
# not larger than zlib at level 6: source code, documentation, a program
cat src/*.rs > "$tmp/code"; cat spec/modules/*.md > "$tmp/text"; head -c 4000000 "$tmp/check" > "$tmp/binary"
"$tmp/check" file 6 "$tmp/code" "$tmp/text" "$tmp/binary" > "$tmp/sizes" || fail "sizes: $(cat "$tmp/sizes")"
[ $zlib != -lz ] || awk '$4 > $3 * 1.005 { bad = 1 } END { exit bad || NR != 3 }' "$tmp/sizes" || fail "larger than zlib: $(cat "$tmp/sizes")"
cat > "$tmp/gz.fdg" <<'FDG'
use zip
fn main() {
	let a = args()
	for i in 0..len(a) { write_file(a[i]+".gz", zip.compress(read_file(a[i]))?) }
}
FDG
printf '' > "$tmp/none"; printf 'a' > "$tmp/one"
"$fledge" run "$tmp/gz.fdg" "$tmp/code" "$tmp/text" "$tmp/binary" "$tmp/none" "$tmp/one" || fail "zip.compress"
for f in code text binary none one; do gzip -dc "$tmp/$f.gz" | cmp - "$tmp/$f" || fail "gzip -d $f"; done
exit $bad
