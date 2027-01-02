#!/bin/bash
# vk (spec/modules/vk.md): the memory of an arena (tests/vk/memory.fdg), which needs no driver; every struct size and field offset of std/vk.fdg against <vulkan/vulkan.h> (when it is
# installed), then tests/vk/triangle.fdg on a real driver (MoltenVK on macOS, lavapipe on Linux CI): an offscreen
# triangle and a compute shader written in Fledge (SPIR-V from `fledge shader`), checked pixel by pixel, with
# `fledge run` and `fledge build --release`. Then examples/vk/swapchain.fdg: a hidden window, its swapchain, 120 frames
# (recreated half way, as on a resize), the last one read back and checked; under Xvfb on Linux when there is no
# display. Without a Vulkan loader, device, SDL2 or display the GPU parts print SKIP.
# Usage: tests/vk.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/vk" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
"$fledge" test "$here/memory.fdg" > "$dir/log" 2>&1 || fail "memory: $(head -c 800 "$dir/log")"
python3 "$here/../../tools/tests_to_main.py" "$here/memory.fdg" "$dir/memory.fdg" && "$fledge" build --release "$dir/memory.fdg" -o "$dir/memory" > "$dir/log" 2>&1 && "$dir/memory" > "$dir/log" 2>&1 || fail "memory --release: $(head -c 800 "$dir/log")"
[ -n "$CI" ] && case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP vk: no Vulkan driver on the Windows runner"; exit $bad ;; esac

# Linux CI (or no /dev/dri): lavapipe only; other ICDs that fail to open a device warn through the loader, which
# the triangle test counts as a validation message
if [ "$(uname -s)" = Linux ] && { [ -n "$CI" ] || [ ! -e /dev/dri ]; } && [ -z "$VK_DRIVER_FILES$VK_ICD_FILENAMES" ]; then
    lvp=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json 2>/dev/null | head -1)
    [ -n "$lvp" ] && export VK_DRIVER_FILES="$lvp" VK_ICD_FILENAMES="$lvp"
fi

inc=""
for d in /opt/homebrew/include /usr/local/include /usr/include; do
    [ -f "$d/vulkan/vulkan.h" ] && { inc="-I$d"; break; }
done
if [ -n "$inc" ]; then
    python3 -I "$here/layout.py" "$here/../../std/vk.fdg" >"$dir/layout.c" || fail "layout.py"
    cc $inc -fsyntax-only "$dir/layout.c" >"$dir/log" 2>&1 || fail "vk layouts differ from vulkan.h: $(grep error "$dir/log" | head -5)"
else
    echo "SKIP vk layouts: no vulkan/vulkan.h"
fi

out=$("$fledge" check "$here/triangle.fdg") || fail "check triangle: $out"
out=$("$fledge" test "$here/shaders.fdg") || fail "test shaders: $out"
"$fledge" shader "$here/shaders.fdg" --target spirv -o "$dir/shaders.spv" >/dev/null || fail "shader to SPIR-V"
if command -v spirv-val >/dev/null; then spirv-val "$dir/shaders.spv" || fail "spirv-val"; else echo "SKIP spirv-val: not installed"; fi
"$fledge" run "$here/triangle.fdg" "$dir/shaders.spv" >"$dir/run" 2>&1
grep -qE "^vk ok$|^SKIP" "$dir/run" || fail "run triangle: $(head -c 800 "$dir/run")"
if grep -q "^SKIP" "$dir/run"; then
    sed -n 's/^SKIP:* \(.*\)/SKIP vk triangle: \1/p' "$dir/run"
else
    grep -q "^validation:" "$dir/run" && fail "validation messages: $(grep validation: "$dir/run" | head -3)"
    "$fledge" build --release "$here/triangle.fdg" -o "$dir/tri" >"$dir/log" 2>&1 || fail "build --release triangle: $(head -c 800 "$dir/log")"
    "$dir/tri" "$dir/shaders.spv" >"$dir/rel" 2>&1
    cmp -s "$dir/run" "$dir/rel" || fail "release differs from run: $(diff "$dir/run" "$dir/rel" | head -6)"
fi
# Vulkan in a window
ex="$here/../../examples/vk"
out=$("$fledge" check "$ex/swapchain.fdg") || fail "check window: $out"
"$fledge" shader "$ex/shaders.fdg" --target spirv -o "$dir/win.spv" >/dev/null || fail "window shaders to SPIR-V"
xvfb=0
if [ "$(uname -s)" = Linux ] && [ -z "$DISPLAY" ] && [ -z "$WAYLAND_DISPLAY" ]; then
    command -v xvfb-run >/dev/null && xvfb=1 || xvfb=2
fi
wrap() { if [ $xvfb = 1 ]; then xvfb-run -a -s "-screen 0 1920x1080x24" "$@"; else "$@"; fi; }
if [ $xvfb = 2 ]; then
    echo "SKIP vk window: no display and no xvfb-run"
else
    wrap "$fledge" run "$ex/swapchain.fdg" "$dir/win.spv" 120 >"$dir/win" 2>&1
    if grep -q "^SKIP" "$dir/win"; then
        sed -n 's/^SKIP:* \(.*\)/SKIP vk window: \1/p' "$dir/win"
    elif grep -q "^window ok$" "$dir/win"; then
        "$fledge" build --release "$ex/swapchain.fdg" -o "$dir/win-rel" >"$dir/log" 2>&1 || fail "build --release window: $(head -c 800 "$dir/log")"
        wrap "$dir/win-rel" "$dir/win.spv" 120 >"$dir/win-rel.out" 2>&1
        grep -q "^window ok$" "$dir/win-rel.out" || fail "release window: $(head -c 800 "$dir/win-rel.out")"
    else
        fail "run window: $(head -c 800 "$dir/win")"
    fi
fi
[ $bad = 0 ] && echo "vk: ok ($(grep -c . "$dir/run") lines: $(grep -E "device|triangle ok|compute ok" "$dir/run" | tr '\n' ' ')$(grep -hE "swapchain|picture ok|frame time" "$dir/win" 2>/dev/null | tr '\n' ' '))"
exit $bad
