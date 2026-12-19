#!/bin/bash
# Objective-C (std/objc.fdg, tools/objc_bindgen.py) and the Metal demo of examples/metal, on macOS only.
# FLEDGE_OBJC_WINDOW=1 also opens the demo window for 60 frames.
# Usage: tests/objc.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
[ "$(uname -s)" = Darwin ] || { echo "SKIP objc: macOS only"; exit 0; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

# the runtime, blocks, classes and structs by value: JIT, then both builds
out=$("$fledge" test "$here/objc/basic.fdg") || fail "test objc/basic: $out"
python3 "$here/../tools/tests_to_main.py" "$here/objc/basic.fdg" "$dir/basic.fdg"
"$fledge" run "$dir/basic.fdg" > "$dir/want" 2>&1 || fail "run objc/basic: $(cat "$dir/want")"
for mode in "" --release; do
    "$fledge" build $mode "$dir/basic.fdg" -o "$dir/basic" > "$dir/log" 2>&1 || { fail "build $mode objc/basic: $(cat "$dir/log")"; continue; }
    "$dir/basic" > "$dir/out" 2>&1 && cmp -s "$dir/want" "$dir/out" || fail "build $mode objc/basic: $(cat "$dir/out")"
done
"$fledge" spec objc | grep -q '^# objc: Objective-C' || fail "spec objc"

# the bindings generator: the file of the demo comes out again, and it compiles
if xcrun --show-sdk-path > /dev/null 2>&1; then
    m="$here/../examples/metal"
    python3 "$here/../tools/objc_bindgen.py" $(cat "$m/bindgen.args") -o "$dir/apple.fdg" 2> "$dir/log" || fail "objc_bindgen: $(cat "$dir/log")"
    grep -q '^fn dispatchThreads_threadsPerThreadgroup(o: ptr, threadsPerGrid: MTLSize' "$dir/apple.fdg" || fail "objc_bindgen: no dispatchThreads"
    grep -q '^fn MTKViewDelegate_drawInMTKView(c: ptr, f: fn(ptr, ptr)) -> bool' "$dir/apple.fdg" || fail "objc_bindgen: no delegate method"
    cmp -s "$dir/apple.fdg" "$m/apple.fdg" || echo "note: examples/metal/apple.fdg differs from this SDK's (regenerate it with the line in examples/metal/README.md)"
fi

# the Metal demo: shaders from Fledge, a render pass and a compute pass checked by pixels and numbers
if "$fledge" shader "$here/../examples/metal/shaders.fdg" --target msl -o "$dir/shaders.metal" > "$dir/log" 2>&1; then
    out=$(cd "$dir" && "$fledge" test "$here/../examples/metal/shaders.fdg") || fail "shaders on the CPU: $out"
    if system_profiler SPDisplaysDataType 2>/dev/null | grep -q Metal; then
        out=$(cd "$dir" && "$fledge" test "$here/../examples/metal/offscreen.fdg") || fail "metal offscreen: $out"
        cp "$here/../examples/metal/gpu.fdg" "$here/../examples/metal/apple.fdg" "$dir/"
        python3 "$here/../tools/tests_to_main.py" "$here/../examples/metal/offscreen.fdg" "$dir/offscreen.fdg"
        "$fledge" build --release "$dir/offscreen.fdg" -o "$dir/offscreen" > "$dir/log" 2>&1 || fail "build --release offscreen: $(cat "$dir/log")"
        (cd "$dir" && ./offscreen > out 2>&1) || fail "offscreen --release: $(cat "$dir/out")"
        if [ -n "$FLEDGE_OBJC_WINDOW" ]; then
            (cd "$dir" && "$fledge" run "$here/../examples/metal/triangle.fdg" --frames 60) > "$dir/out" 2>&1
            grep -q '^60 frames, squares\[9\] = 81' "$dir/out" || fail "window: $(cat "$dir/out")"
        else
            echo "SKIP metal window: FLEDGE_OBJC_WINDOW is not set"
        fi
    else
        echo "SKIP metal: no Metal device"
    fi
else
    fail "fledge shader: $(cat "$dir/log")"
fi
[ $bad = 0 ] && echo "objc ok"
exit $bad
