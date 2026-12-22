#!/bin/bash
# Writes tools/fledge-interp.order, the order of functions for the macOS linker (build.rs): the code that
# `fledge run --interpret` of a short script runs lies together in fledge-interp, so that a start touches fewer pages.
# Runs the scripts of tools/order in the plain build with a trap at each function (tools/order_calls.c, a few seconds):
# unlike tools/order.sh this sees the C runtime and the code of Rust's std too. First come the functions that most of
# the scripts call. Run it again after large changes and after a new dependency, version or rustc (the names change then;
# tests/interp_lite.sh says so). Needs a Mac with Apple silicon.
# Usage: tools/order_interp.sh [folder with fledge and fledge-interp]
set -e
cd "$(dirname "$0")/.."
dir=${1:-target/release}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp "$dir/fledge" "$dir/fledge-interp" "$tmp" # a build that runs meanwhile does not change them
cc -O2 -Wall -dynamiclib tools/order_calls.c -o "$tmp/calls.dylib"
nm -n "$tmp/fledge-interp" | awk 'NF == 3 && ($2 == "t" || $2 == "T") && $3 != "__mh_execute_header" { print substr($1, 9), $3 }' > "$tmp/syms"
cut -d' ' -f1 "$tmp/syms" > "$tmp/funcs"
for f in tools/order/*.fdg; do
    DYLD_INSERT_LIBRARIES="$tmp/calls.dylib" ORDER_FUNCS="$tmp/funcs" ORDER_OUT="$tmp/$(basename "$f" .fdg).calls" \
        "$tmp/fledge" run --interpret "$f" > /dev/null
done
{ echo "# $(rustc --version)"; python3 - "$tmp/syms" "$tmp"/*.calls; } > tools/fledge-interp.order <<'PY'
import bisect, sys
syms = [l.split() for l in open(sys.argv[1])]
at = [int(a, 16) for a, _ in syms]
runs = {}
for f in sys.argv[2:]:
    for i in dict.fromkeys(bisect.bisect_left(at, int(l, 16)) for l in open(f)):
        runs.setdefault(i, []).append(f)
# equal functions lie at one address under several names, and one name can stand for several local functions
print(*dict.fromkeys(n for i in sorted(runs, key=lambda i: -len(runs[i])) for _, n in syms[i:bisect.bisect_right(at, at[i])]), sep="\n")
PY
echo "tools/fledge-interp.order: $(wc -l < tools/fledge-interp.order) functions"
