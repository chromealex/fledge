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
    printf 'use fs\n@export\nfn room() -> int { return len(fs.temp_dir()??"") }\n' >"$dir/files.fdg"
    "$fledge" build --release --lib static --target wasm32-emscripten "$dir/files.fdg" -o "$dir/files.c" >"$dir/log" 2>&1 && emcc -w -I"$dir" -c "$dir/files.c" -o "$dir/files.o" >>"$dir/log" 2>&1 || fail "fs: $(head -c 2000 "$dir/log")"
    for o in -O0 -O3; do
        emcc $o -w -I"$dir" "$here/emscripten/main.c" "$dir/page.c" --js-library "$dir/page.js" -sALLOW_MEMORY_GROWTH -o "$dir/main.js" >"$dir/log" 2>&1 || { fail "emcc $o: $(head -c 2000 "$dir/log")"; continue; }
        out=$(node "$dir/main.js" 2>&1)
        [ "$out" = "$(printf 'both ways: 1009.5\nbefore: 0 calls\nafter: 100 calls, sum 5050')" ] || fail "node $o: $out"
    done
else
    echo "SKIP emscripten: no emcc"
fi
# with --emit-c a library may spawn: whoever compiles the C has threads (here nothing compiles it, the SDK is empty scripts)
mkdir -p "$dir/sdk/bin" "$dir/sdk/share/wasi-sysroot"
for t in clang llvm-ar llvm-ranlib wasm-ld; do printf '#!/bin/sh\nfor a; do case "$p" in -o) : >"$a";; esac; p=$a; done\n' >"$dir/sdk/bin/$t"; chmod +x "$dir/sdk/bin/$t"; done
printf 'fn _twice(n: int) -> int { return n*2 }\n@export\nfn both(n: int) -> int { return wait(spawn _twice(n))+1 }\n' >"$dir/tasks.fdg"
out=$(WASI_SDK_PATH="$dir/sdk" "$fledge" build --lib static --target wasm32-browser "$dir/tasks.fdg" -o "$dir/libtasks.a" 2>&1)
[[ "$out" == *FDG0017*spawn* ]] || fail "spawn without --emit-c: $out"
out=$(WASI_SDK_PATH="$dir/sdk" "$fledge" build --lib static --target wasm32-browser "$dir/tasks.fdg" -o "$dir/libtasks.a" --emit-c "$dir/tasks.c" 2>&1)
{ [[ "$out" != *FDG0017* ]] && grep -q pthread_create "$dir/tasks.c"; } || fail "spawn with --emit-c: $out"
[ $bad = 0 ] && echo "emscripten ok"
exit $bad
