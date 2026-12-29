#!/bin/bash
# `fledge build --target wasm32-emscripten` (spec/interop.md): emcc builds a program with a library that uses
# JavaScript, node runs it. Without emcc only the files are checked.
# Usage: tests/emscripten.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $1"; bad=1; }
out=$("$fledge" build --release --lib static --target wasm32-emscripten "$here/emscripten/page.fdg" -o "$dir/page.c" 2>&1)
[[ "$out" == *'"ok":true'*page.js*page.h* ]] || fail "library: $out"
grep -q 'fdg_js_stringify' "$dir/page.js" && fail "the JavaScript has functions that nothing calls"
grep -q 'fledge_js_scratch' "$dir/page.c" && fail "names that a second library would have too"
out=$("$fledge" build --target wasm32-emscripten "$here/emscripten/page.fdg" -o "$dir/program.wasm" 2>&1)
[[ "$out" == *"--lib static"* ]] || fail "a program: $out"
out=$("$fledge" build --lib static --target wasm32-emscripten "$here/emscripten/page.fdg" -o "$dir/page.a" 2>&1)
[[ "$out" == *".c"* ]] || fail "an archive: $out"
if command -v emcc >/dev/null; then
    for o in -O0 -O3; do
        emcc $o -w -I"$dir" "$here/emscripten/main.c" "$dir/page.c" --js-library "$dir/page.js" -sALLOW_MEMORY_GROWTH -o "$dir/main.js" >"$dir/log" 2>&1 || { fail "emcc $o: $(head -c 2000 "$dir/log")"; continue; }
        out=$(node "$dir/main.js" 2>&1)
        [ "$out" = "$(printf 'both ways: 1009.5\nbefore: 0 calls\nafter: 100 calls, sum 5050')" ] || fail "node $o: $out"
    done
else
    echo "SKIP emscripten: no emcc"
fi
[ $bad = 0 ] && echo "emscripten ok"
exit $bad
