#!/bin/bash
# Objective-C (std/objc.fdg, tools/objc_bindgen.py) and the Metal demo of examples/metal, on macOS only.
# FLEDGE_OBJC_WINDOW=1 also opens the demo window for 60 frames.
# Usage: tests/objc.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
[ "$(uname -s)" = Darwin ] || { echo "SKIP objc: macOS only"; exit 0; }
dir=$(mktemp -d)
# `leaks` leaves the program it has checked behind, stopped, on Intel Macs with macOS 15: no signal but KILL ends it. The
# Intel runner of CI (a virtual machine) froze in about a third of runs since 20 Dec 2026, with no step timeout and no log,
# once also during the section with `leaks` (run 51119113409), so `leaks` runs only on Apple chips; ASan runs on both.
# Programs of this folder that are still there are ended.
leaks_here=$([ "$(uname -m)" = arm64 ] && echo 1)
[ -n "$leaks_here" ] || echo "SKIP objc leaks: \`leaks\` leaves stopped programs on Intel Macs, and the CI machine froze around them"
clean() { trap '' HUP; pkill -KILL -f "^$dir/"; rm -rf "$dir"; }
trap clean EXIT
# OBJC_PART=NAME runs one section: objects, lib, embed, grow_memory, frames, bindgen or metal. CI on Intel Macs runs
# them as separate steps, to see which one the runner freezes in (see .github/workflows/ci.yml).
part() { [ -z "$OBJC_PART" ] || [ "$OBJC_PART" = "$1" ]; }
bad=0
fail() { echo "FAIL $*"; bad=1; }

if part objects; then
# the runtime, blocks, classes and structs by value (basic), objects released by their regions (own), in long-lived data
# and in callbacks (keep), data of the program that callbacks grow (grow),
# objects whose owner lets them go in a callback (held): JIT, then both builds, a build with ASan, and `leaks`
for t in basic own keep grow held; do
    out=$("$fledge" test "$here/objc/$t.fdg") || fail "test objc/$t: $out"
    python3 "$here/../tools/tests_to_main.py" "$here/objc/$t.fdg" "$dir/$t.fdg"
    "$fledge" run "$dir/$t.fdg" > "$dir/want" 2>&1 || fail "run objc/$t: $(cat "$dir/want")"
    for mode in "" --release; do
        "$fledge" build $mode "$dir/$t.fdg" -o "$dir/$t" ${mode:+--emit-c "$dir/$t.c"} > "$dir/log" 2>&1 || { fail "build $mode objc/$t: $(cat "$dir/log")"; continue; }
        "$dir/$t" > "$dir/out" 2>&1 && cmp -s "$dir/want" "$dir/out" || fail "build $mode objc/$t: $(cat "$dir/out")"
    done
    # objects that nothing holds and nobody released
    if [ -n "$leaks_here" ]; then
        (cd "$dir" && MallocStackLogging=0 leaks --atExit -- "$dir/$t") > "$dir/out" 2>&1
        grep -q ' 0 leaks for 0 total leaked bytes' "$dir/out" || fail "leaks objc/$t: $(grep -A20 'leaks for\|cannot\|rror' "$dir/out" | head -30)"
    fi
    # a use of freed memory, of objects too
    xcrun clang -O1 -g -w -fsanitize=address $(file "$fledge" | grep -q x86_64 && echo -arch x86_64) "$dir/$t.c" -o "$dir/$t.asan" -framework Foundation -lobjc > "$dir/log" 2>&1 || { fail "asan build objc/$t: $(head -20 "$dir/log")"; continue; }
    "$dir/$t.asan" > "$dir/out" 2>&1 && cmp -s "$dir/want" "$dir/out" || fail "asan objc/$t: $(head -40 "$dir/out")"
done
out=$("$fledge" test --interpret "$here/objc/own.fdg") || fail "test --interpret objc/own: $out"
fi # objects
if part lib; then
# a library: the objects that a call left are released at the next one
for mode in "" --release; do
    "$fledge" build $mode --lib static "$here/objc/lib.fdg" -o "$dir/lib.a" > "$dir/log" 2>&1 || { fail "build $mode --lib objc/lib: $(cat "$dir/log")"; continue; }
    xcrun clang -I"$dir" $(file "$fledge" | grep -q x86_64 && echo -arch x86_64) "$here/objc/lib.c" "$dir/lib.a" -framework Foundation -lobjc -o "$dir/libhost" > "$dir/log" 2>&1 || { fail "host of objc/lib: $(head -20 "$dir/log")"; continue; }
    out=$("$dir/libhost" 2> "$dir/err") && [ "$out" = 10890 ] || fail "host of objc/lib, ${mode:-debug}: $out $(head -c 800 "$dir/err")"
    # 1000 errors, and 2000 calls that each grow 160 KB in callbacks; a debug library keeps up to 256 MB of old calls
    peak=$(sed -n 's/^peak \([0-9]*\) MB$/\1/p' "$dir/err")
    [ "${peak:-9999}" -lt $([ -n "$mode" ] && echo 150 || echo 330) ] || fail "host of objc/lib, ${mode:-debug}: peak ${peak:-unknown} MB"
done
# the same library with AddressSanitizer
mkdir -p "$dir/asan"
"$fledge" build --lib static --asan "$here/objc/lib.fdg" -o "$dir/asan/lib.a" > "$dir/log" 2>&1 || fail "build --lib --asan objc/lib: $(cat "$dir/log")"
xcrun clang -fsanitize=address -I"$dir/asan" $(file "$fledge" | grep -q x86_64 && echo -arch x86_64) "$here/objc/lib.c" "$dir/asan/lib.a" -framework Foundation -lobjc -o "$dir/asan/libhost" > "$dir/log" 2>&1 || fail "asan host of objc/lib: $(head -20 "$dir/log")"
out=$("$dir/asan/libhost" 2> "$dir/err") && [ "$out" = 10890 ] || fail "asan host of objc/lib: $out $(grep -v '^{' "$dir/err" | head -c 1500)"
# every way in which the runtime gives memory back ends the large data that callbacks made
"$fledge" build --release "$here/objc/grow_memory.fdg" -o "$dir/prog" --emit-c "$dir/prog.c" > "$dir/log" 2>&1 || fail "build objc/grow_memory: $(cat "$dir/log")"
xcrun clang -O1 -g -w -fsanitize=address "-DPROGRAM=\"$dir/prog.c\"" "$here/objc/ends.c" -framework Foundation -lobjc -o "$dir/ends" > "$dir/log" 2>&1 || fail "build objc/ends: $(head -20 "$dir/log")"
out=$("$dir/ends" 2>&1) && [ "$out" = "ends ok" ] || fail "objc/ends: $(echo "$out" | head -c 1500)"
fi # lib
if part embed; then
# a memory limit of an embedded program, in machine code: blocks need it
if [ -f "$(dirname "$fledge")/libfledge.a" ]; then
    xcrun clang -I"$here/../include" $(file "$fledge" | grep -q x86_64 && echo -arch x86_64) "$here/objc/embed.c" "$(dirname "$fledge")/libfledge.a" -framework Foundation -lobjc -lm -o "$dir/embed" > "$dir/log" 2>&1 || fail "host of objc/embed: $(head -20 "$dir/log")"
    read -r ok peak <<< "$("$dir/embed" 2> "$dir/err" | tee "$dir/out")"
    [ "$ok" = ok ] && [ "${peak:-9999}" -lt 120 ] || fail "objc/embed: $(head -c 800 "$dir/out" "$dir/err")"
else
    fail "no libfledge.a next to $fledge"
fi
fi # embed
if part grow_memory; then
# memory of arrays and maps that callbacks grow and a loop replaces, or a task owns: 80 and 200 KB in each of 4000 rounds,
# 300 to 800 MB if they stayed
for mode in "" --release; do
    "$fledge" build $mode "$here/objc/grow_memory.fdg" -o "$dir/gm" > "$dir/log" 2>&1 || { fail "build $mode objc/grow_memory: $(cat "$dir/log")"; continue; }
    for c in array map task; do
        out=$( { /usr/bin/time -l "$dir/gm" $c; } 2>&1 | awk 'NR==1{n=$1} /maximum resident/{printf "%s %d", n, $1/1048576}')
        read -r n peak <<< "$out"
        [ "$n" = $([ $c = map ] && echo 20000000 || echo 80000000) ] && [ "${peak:-9999}" -lt 150 ] || fail "objc/grow_memory $mode $c: $out MB"
    done
done
fi # grow_memory
if part frames; then
# frames that change long-lived data in the ways of spec/memory.md that keep memory flat: 200 MB and more if they did not
for mode in "" --release; do
    "$fledge" build $mode "$here/objc/frames.fdg" -o "$dir/frames" > "$dir/log" 2>&1 || { fail "build $mode objc/frames: $(cat "$dir/log")"; continue; }
    while read -r c n want; do
        out=$( { /usr/bin/time -l "$dir/frames" $c $n; } 2>&1 | awk 'NR==1{o=$0} /maximum resident/{printf "%d %s", $1/1048576, o}')
        read -r peak got <<< "$out"
        [ "$got" = "$want" ] && [ "${peak:-9999}" -lt 60 ] || fail "objc/frames $mode $c: wanted $want and less than 60 MB, got $out"
    done <<'F'
grow 60000 60000 60000 0
pop_500 60000 60000 500 0
pop_5000 60000 60000 5000 0
title 60000 60000 0 11
local 60000 300000000 0 0
F
done
"$fledge" spec objc | grep -q '^# objc: Objective-C' || fail "spec objc"

fi # frames
if part bindgen; then # (not indented: the section holds a here-document)
# the bindings generator: the file of the demo comes out again, and it compiles
if xcrun --show-sdk-path > /dev/null 2>&1; then
    m="$here/../examples/metal"
    python3 "$here/../tools/objc_bindgen.py" $(cat "$m/bindgen.args") -o "$dir/apple.fdg" 2> "$dir/log" || fail "objc_bindgen: $(cat "$dir/log")"
    grep -q '^fn dispatchThreads_threadsPerThreadgroup(o: objc.id, threadsPerGrid: MTLSize' "$dir/apple.fdg" || fail "objc_bindgen: no dispatchThreads"
    grep -q '^fn MTKViewDelegate_drawInMTKView(c: objc.id, f: fn(objc.id, objc.id)) -> bool' "$dir/apple.fdg" || fail "objc_bindgen: no delegate method"
    "$fledge" fmt "$dir/apple.fdg" > /dev/null || fail "fmt of the bindings"
    cmp -s "$dir/apple.fdg" "$m/apple.fdg" || echo "note: examples/metal/apple.fdg differs from this SDK's (regenerate it with the line in examples/metal/README.md)"
    # a value that is another one on the other kind of Mac stops it; BOOL has another encoding there and does not
    python3 - "$here/../tools" > "$dir/log" 2>&1 <<'PY' || fail "objc_bindgen: arm64 against x86-64: $(cat "$dir/log")"
import sys
sys.path.insert(0, sys.argv[1])
sys.dont_write_bytecode = True
from objc_bindgen import Probe, same_on_intel
def both(structs, consts):
    return [Probe(["Foundation"], structs, consts, ["-target", t + "-apple-macos12.0"]) for t in ("arm64", "x86_64")]
same_on_intel(*both(["NSRange", "NSDecimal"], ["NSOrderedAscending", "__INT_MAX__"]))
arm, intel = both(["NSRange"], ["__LDBL_DIG__", "__INT_MAX__"])
arm.structs["Flag"], intel.structs["Flag"] = (1, "{Flag=B}"), (1, "{Flag=c}")
try:
    same_on_intel(arm, intel)
except SystemExit as e:
    assert "__LDBL_DIG__" in str(e) and "Flag" not in str(e) and "__INT_MAX__" not in str(e) and "NSRange" not in str(e), e
else:
    sys.exit("no error for __LDBL_DIG__")
PY
else
    echo "SKIP objc_bindgen: no macOS SDK"
fi

fi # bindgen
if part metal; then
# the Metal demo: shaders from Fledge, a render pass and a compute pass checked by pixels and numbers
if "$fledge" shader "$here/../examples/metal/shaders.fdg" --target msl -o "$dir/shaders.metal" > "$dir/log" 2>&1; then
    out=$(cd "$dir" && "$fledge" test "$here/../examples/metal/shaders.fdg") || fail "shaders on the CPU: $out"
    # asks Metal itself, without Fledge: system_profiler does not name it on virtual arm64 Macs, which have it
    printf '%s\n' '#import <Metal/Metal.h>' 'int main(void) { return MTLCreateSystemDefaultDevice() ? 0 : 3; }' > "$dir/has.m"
    clang "$dir/has.m" -framework Metal -framework Foundation -o "$dir/has" || fail "has.m does not build"
    "$dir/has"; has=$?
    if [ $has != 3 ]; then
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
fi # metal
[ $bad = 0 ] && echo "objc ok"
exit $bad
