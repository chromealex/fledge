#!/bin/bash
# vk (spec/modules/vk.md): every struct size and field offset of std/vk.fdg against <vulkan/vulkan.h> (when it is
# installed), then tests/vk/triangle.fdg on a real driver (MoltenVK on macOS, lavapipe on Linux CI): an offscreen
# triangle and a compute shader written in Fledge (SPIR-V from `fledge shader`), checked pixel by pixel, with
# `fledge run` and `fledge build --release`. Then examples/vk/swapchain.fdg: a hidden window, its swapchain, 120 frames
# (recreated half way, as on a resize), the last one read back and checked; under Xvfb on Linux when there is no
# display. Without a Vulkan loader, device, SDL2 or display the GPU parts print SKIP, or fail with FLEDGE_TEST_VK=1 (CI
# on Linux and Windows).
# Usage: tests/vk.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/vk" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
lacks() { if [ -n "${FLEDGE_TEST_VK:-}" ]; then fail "$1"; else echo "SKIP $1"; fi; }
lf() { tr -d '\r' < "$1" > "$1.lf" && mv "$1.lf" "$1"; } # without the \r of Windows
win=; exe=
case "$(uname -s)" in MINGW* | MSYS*) win=1 exe=.exe; here=$(cygpath -m "$here") dir=$(cygpath -m "$dir"); export MSYS2_ARG_CONV_EXCL='*' ;; esac

# Windows: Mesa's driver and SDL2 of MSYS2 need the libstdc++ of MSYS2, not the one of the compiler on PATH
gpu() { if [ -n "$win" ]; then PATH=/c/msys64/mingw64/bin:$PATH "$@"; else "$@"; fi; }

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
if [ -n "$win" ]; then # MSYS2 (pacman -S mingw-w64-ucrt-x86_64-vulkan-headers): only these headers, not its C library
    for d in "${VULKAN_SDK:+$(cygpath -u "${VULKAN_SDK:-/}")/Include}" /c/msys64/ucrt64/include /c/msys64/mingw64/include; do
        [ -f "$d/vulkan/vulkan.h" ] && { mkdir "$dir/inc" && cp -r "$d/vulkan" "$dir/inc/" && { [ ! -d "$d/vk_video" ] || cp -r "$d/vk_video" "$dir/inc/"; }; inc="-I$dir/inc"; break; }
    done
fi
if [ -n "$inc" ]; then
    python3 -I "$here/layout.py" "$here/../../std/vk.fdg" >"$dir/layout.c" || fail "layout.py"
    cc $inc -fsyntax-only "$dir/layout.c" >"$dir/log" 2>&1 || fail "vk layouts differ from vulkan.h: $(grep error "$dir/log" | head -5)"
else
    lacks "vk layouts: no vulkan/vulkan.h"
fi

out=$("$fledge" check "$here/triangle.fdg") || fail "check triangle: $out"
out=$("$fledge" test "$here/shaders.fdg") || fail "test shaders: $out"
"$fledge" shader "$here/shaders.fdg" --target spirv -o "$dir/shaders.spv" >/dev/null || fail "shader to SPIR-V"
if command -v spirv-val >/dev/null; then spirv-val "$dir/shaders.spv" || fail "spirv-val"; else echo "SKIP spirv-val: not installed"; fi
gpu "$fledge" run "$here/triangle.fdg" "$dir/shaders.spv" >"$dir/run" 2>&1; lf "$dir/run"
grep -qE "^vk ok$|^SKIP" "$dir/run" || fail "run triangle: $(head -c 800 "$dir/run")"
if grep -q "^SKIP" "$dir/run"; then
    lacks "vk triangle: $(sed -n 's/^SKIP:* //p' "$dir/run")"
else
    grep -q "^validation:" "$dir/run" && fail "validation messages: $(grep validation: "$dir/run" | head -3)"
    "$fledge" build --release "$here/triangle.fdg" -o "$dir/tri$exe" >"$dir/log" 2>&1 || fail "build --release triangle: $(head -c 800 "$dir/log")"
    gpu "$dir/tri$exe" "$dir/shaders.spv" >"$dir/rel" 2>&1; lf "$dir/rel"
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
wrap() { if [ $xvfb = 1 ]; then xvfb-run -a -s "-screen 0 1920x1080x24" "$@"; else gpu "$@"; fi; }
if [ $xvfb = 2 ]; then
    lacks "vk window: no display and no xvfb-run"
else
    wrap "$fledge" run "$ex/swapchain.fdg" "$dir/win.spv" 120 >"$dir/win" 2>&1; lf "$dir/win"
    if grep -q "^SKIP" "$dir/win"; then
        lacks "vk window: $(sed -n 's/^SKIP:* //p' "$dir/win")"
    elif grep -q "^window ok$" "$dir/win"; then
        "$fledge" build --release "$ex/swapchain.fdg" -o "$dir/win-rel$exe" >"$dir/log" 2>&1 || fail "build --release window: $(head -c 800 "$dir/log")"
        wrap "$dir/win-rel$exe" "$dir/win.spv" 120 >"$dir/win-rel.out" 2>&1; lf "$dir/win-rel.out"
        grep -q "^window ok$" "$dir/win-rel.out" || fail "release window: $(head -c 800 "$dir/win-rel.out")"
    else
        fail "run window: $(head -c 800 "$dir/win")"
    fi
fi
[ $bad = 0 ] && echo "vk: ok ($(grep -c . "$dir/run") lines: $(grep -E "device|triangle ok|compute ok" "$dir/run" | tr '\n' ' ')$(grep -hE "swapchain|picture ok|frame time" "$dir/win" 2>/dev/null | tr '\n' ' '))"
exit $bad
