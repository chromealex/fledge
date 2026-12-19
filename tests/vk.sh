#!/bin/bash
# vk (spec/modules/vk.md): every struct size and field offset of std/vk.fdg against <vulkan/vulkan.h> (when it is
# installed), then tests/vk/triangle.fdg on a real driver (MoltenVK on macOS, lavapipe on Linux CI): an offscreen
# triangle and a compute shader written in Fledge (SPIR-V from `fledge shader`), checked pixel by pixel, with
# `fledge run` and `fledge build --release`. Without a Vulkan loader or device the GPU part prints SKIP.
# Usage: tests/vk.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/vk" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP vk: no Vulkan driver on the Windows runner"; exit 0 ;; esac

inc=""
for d in /opt/homebrew/include /usr/local/include /usr/include; do
    [ -f "$d/vulkan/vulkan.h" ] && { inc="-I$d"; break; }
done
if [ -n "$inc" ]; then
    python3 -I "$here/layout.py" "$here/../../std/vk.fdg" >"$dir/layout.c" 2>/dev/null
    cc $inc -fsyntax-only "$dir/layout.c" >"$dir/log" 2>&1 || fail "vk layouts differ from vulkan.h: $(grep error "$dir/log" | head -5)"
else
    echo "SKIP vk layouts: no vulkan/vulkan.h"
fi

out=$("$fledge" check "$here/triangle.fdg") || fail "check triangle: $out"
out=$("$fledge" test "$here/shaders.fdg") || fail "test shaders: $out"
"$fledge" shader "$here/shaders.fdg" --target spirv -o "$dir/shaders.spv" >/dev/null || fail "shader to SPIR-V"
if command -v spirv-val >/dev/null; then spirv-val "$dir/shaders.spv" || fail "spirv-val"; fi
"$fledge" run "$here/triangle.fdg" "$dir/shaders.spv" >"$dir/run" 2>&1
grep -qE "^vk ok$|^SKIP" "$dir/run" || fail "run triangle: $(head -c 800 "$dir/run")"
if grep -q "^SKIP" "$dir/run"; then
    echo "$(grep SKIP "$dir/run") (vk triangle)"
else
    grep -q "^validation:" "$dir/run" && fail "validation messages: $(grep validation: "$dir/run" | head -3)"
    "$fledge" build --release "$here/triangle.fdg" -o "$dir/tri" >"$dir/log" 2>&1 || fail "build --release triangle: $(head -c 800 "$dir/log")"
    "$dir/tri" "$dir/shaders.spv" >"$dir/rel" 2>&1
    cmp -s "$dir/run" "$dir/rel" || fail "release differs from run: $(diff "$dir/run" "$dir/rel" | head -6)"
fi
[ $bad = 0 ] && echo "vk: ok ($(grep -c . "$dir/run") lines: $(grep -E "device|triangle ok|compute ok" "$dir/run" | tr '\n' ' '))"
exit $bad
