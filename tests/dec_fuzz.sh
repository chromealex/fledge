#!/bin/bash
# Inputs that once broke a decoder of a standard module (found by tools/difffuzz/decfuzz.py): the harness
# tools/difffuzz/decoders.fdg must print the same in the JIT, the interpreter and a release build, and a release
# build with AddressSanitizer and UBSan must stay quiet.
# Usage: tests/dec_fuzz.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=$(realpath "${1:-$here/../target/release/fledge}")
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/dec_fuzz.sh: no ASan with MinGW"; exit 0 ;; esac
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
h=$here/../tools/difffuzz/decoders.fdg
bad=0
. "$(dirname "$0")/lib/skip.sh"
fail() { echo "FAIL $*"; bad=1; }
FLEDGE_CACHE=off "$fledge" build --release --emit-c "$dir/d.c" "$h" -o "$dir/rel" > "$dir/log" 2>&1 || { fail "release build: $(head -c 600 "$dir/log")"; exit 1; }
cc=$(command -v clang || command -v cc)
asan=1
cc_takes "$cc" -fsanitize=address,undefined || { echo "SKIP dec_fuzz sanitizers: $cc has no ASan here"; asan=; }
[ -z "$asan" ] || "$cc" -O1 -g -fwrapv -fno-math-errno -w -fsanitize=address,undefined -fno-sanitize-recover=all "$dir/d.c" -o "$dir/asan" -lm -pthread 2> "$dir/log" ||
    { fail "build with sanitizers: $(head -c 600 "$dir/log")"; asan=; }
for f in "$here"/fuzz/dec/*.in; do
    "$fledge" run "$h" < "$f" > "$dir/jit" 2>&1
    "$fledge" run --interpret "$h" < "$f" > "$dir/vm" 2>&1
    "$dir/rel" < "$f" > "$dir/rel.out" 2>&1
    cmp -s "$dir/jit" "$dir/vm" || fail "${f##*/}: interpreter differs from the JIT"
    cmp -s "$dir/jit" "$dir/rel.out" || fail "${f##*/}: release build differs from the JIT"
    if [ -n "$asan" ]; then
        ASAN_OPTIONS=detect_leaks=0 "$dir/asan" < "$f" > "$dir/asan.out" 2>&1 || fail "${f##*/}: sanitizer: $(grep -m 3 -E 'ERROR|runtime error' "$dir/asan.out")"
        cmp -s "$dir/jit" "$dir/asan.out" || fail "${f##*/}: sanitizer build differs from the JIT"
    fi
done
[ $bad = 0 ] && echo "decoder fuzz inputs: ok"
exit $bad
