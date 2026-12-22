#!/bin/bash
# Writes tools/fledge.order, the order of functions for the macOS linker (build.rs, tools/embed_lib.sh): the code that
# `fledge run` and `fledge run --interpret` of a short script run lies together, and after it the code that a C host
# of libfledge runs to load bench/embed/game.fdg and call it, so that starting touches fewer pages of the binary
# (hello world: 6.0 -> 3.7 MB peak memory). Builds fledge with function-level sanitizer coverage in a target folder of
# its own, runs the scripts, and lists the functions in the order of their first call. Functions that a later version
# lacks are ignored by the linker, new ones go after the listed ones; run it again after large changes.
# Usage: tools/order.sh [target folder for the instrumented build]
set -e
cd "$(dirname "$0")/.."
dir=${1:-target/order}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cc -O2 -c tools/order_cov.c -o "$tmp/cov.o"
RUSTFLAGS="-C passes=sancov-module -C llvm-args=-sanitizer-coverage-level=1 -C llvm-args=-sanitizer-coverage-trace-pc-guard -C link-arg=$tmp/cov.o" \
    CARGO_TARGET_DIR="$dir" cargo build --release -j "${JOBS:-6}" --bin fledge --lib
fledge="$dir/release/fledge"
printf 'print("hello")\n' > "$tmp/hello.fdg"
python3 tools/tests_to_main.py tests/ok/short_forms.fdg "$tmp/short.fdg"
for f in hello short; do
    for mode in --interpret ""; do
        ORDER_OUT="$tmp/order.txt" "$fledge" run $mode "$tmp/$f.fdg" > /dev/null
    done
done
cc -O2 -DENGINE_FLEDGE -Iinclude bench/embed/host.c "$dir/release/libfledge.a" "$tmp/cov.o" -o "$tmp/host" -lm -lpthread
for args in "load" "from_host" "events" "load jit" "from_host jit"; do
    ORDER_OUT="$tmp/order_embed.txt" "$tmp/host" bench/embed $args > /dev/null
done
nm -n "$fledge" | awk 'NF == 3 && ($2 == "t" || $2 == "T") { print $1, $3 }' > "$tmp/syms.txt"
nm -n "$tmp/host" | awk 'NF == 3 && ($2 == "t" || $2 == "T") { print $1, $3 }' > "$tmp/syms_embed.txt"
# names the plain build has (instrumented code is inlined differently): the others would only make the file longer
{ nm target/release/fledge; nm target/release/libfledge.a; } 2> /dev/null | awk '{ print $NF }' > "$tmp/plain.txt" || true
python3 - "$tmp/plain.txt" "$tmp/syms.txt" "$tmp/order.txt" "$tmp/syms_embed.txt" "$tmp/order_embed.txt" > tools/fledge.order <<'PY'
import bisect, sys
plain = set(l.strip() for l in open(sys.argv[1]))
seen = set()
for s, o in [(sys.argv[2], sys.argv[3]), (sys.argv[4], sys.argv[5])]:
    syms = [l.split() for l in open(s)]
    at = [int(a, 16) for a, _ in syms]
    for l in open(o):
        i = bisect.bisect_right(at, 0x100000000 + int(l, 16)) - 1
        n = syms[i][1]
        if i >= 0 and n not in seen and (n in plain or not plain):
            seen.add(n)
            print(n)
PY
echo "tools/fledge.order: $(wc -l < tools/fledge.order) functions"
