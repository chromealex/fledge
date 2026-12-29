#!/bin/bash
# gl (spec/modules/gl.md): tests/gl/triangle.fdg on a real driver (Mesa's llvmpipe on Linux CI) with `fledge run` and
# `fledge build --release`: a context without a window, a triangle read back, a compute shader. Then the C side against
# the headers of OpenGL ES, when they are installed. Without EGL or a driver it prints SKIP.
# Usage: tests/gl.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/gl" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
out=$("$fledge" check "$here/triangle.fdg") || fail "check: $out"
"$fledge" run "$here/triangle.fdg" >"$dir/run" 2>&1
grep -qE "^gl ok$|^SKIP" "$dir/run" || fail "run: $(head -c 800 "$dir/run")"
if grep -q "^SKIP" "$dir/run"; then
    sed -n 's/^SKIP:* \(.*\)/SKIP gl: \1/p' "$dir/run"
else
    "$fledge" build --release "$here/triangle.fdg" -o "$dir/tri" >"$dir/log" 2>&1 || fail "build --release: $(head -c 800 "$dir/log")"
    "$dir/tri" >"$dir/rel" 2>&1
    cmp -s "$dir/run" "$dir/rel" || fail "release differs from run: $(diff "$dir/run" "$dir/rel" | head -6)"
fi
if [ -f /usr/include/GLES3/gl32.h ]; then
    # every constant, and the number of parameters of every command
    python3 -I "$here/headers.py" "$here/../../std" >"$dir/check.c" && cc -fsyntax-only "$dir/check.c" >"$dir/log" 2>&1 || fail "gl differs from gl32.h: $(grep error "$dir/log" | head -5)"
else
    echo "SKIP gl headers: no GLES3/gl32.h"
fi
# for WebAssembly only a library may have gl: the C of --emit-c is for Emscripten
printf 'use gl\n@export\nfn wide() -> int { return gl.integer(gl.MAX_TEXTURE_SIZE) }\n' >"$dir/wide.fdg"
out=$("$fledge" build --lib static --target wasm32-browser "$dir/wide.fdg" -o "$dir/wide.a" --emit-c "$dir/wide.c" 2>&1)
[[ "$out" == *FDG0017* ]] && fail "a library for wasm32: $out"
out=$("$fledge" build --target wasm32-browser "$here/triangle.fdg" -o "$dir/tri.wasm" 2>&1)
[[ "$out" == *FDG0017* ]] || fail "a program for wasm32: $(head -c 300 <<<"$out")"
[ $bad = 0 ] && echo "gl ok"
exit $bad
