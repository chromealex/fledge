#!/bin/bash
# `@export fn` and `fledge build --release --lib`: C and C++ hosts (tests/export) link the static and the shared
# library and check every type mapping, callbacks, errors, memory rules and threads; then the errors of FDG0019.
# Debug libraries (`build --lib`, also with --asan): the same hosts, and stale.cpp, which keeps results too long
# and must get FDG1031 (a release library does not check); --prefix; @c structs (cstruct.fdg, cstruct.cpp).
# light.fdg, light.c: the short calls of functions that only compute.
# Usage: tests/export.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; mac=
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; Darwin) mac=1 ;; esac
cc=${CC:-cc}
cxx=$(command -v c++ || command -v g++ || command -v clang++)
flags="-O1 -Wall -Wextra -Wno-unused-parameter"
[ -n "$win" ] && flags="$flags -D__USE_MINGW_ANSI_STDIO=1" # %lld and %g as elsewhere
shared_name() { if [ -n "$win" ]; then echo "$1.dll"; elif [ -n "$mac" ]; then echo "lib$1.dylib"; else echo "lib$1.so"; fi; }
# runs a host and compares its output (without \r: Windows) with a file
check() { # name, program, wanted output
    "$2" > "$dir/out" 2>&1 || { fail "$1: exit $?: $(tail -3 "$dir/out")"; return; }
    tr -d '\r' < "$dir/out" > "$dir/lf"
    cmp -s "$dir/lf" "$3" || fail "$1: output differs: $(diff "$3" "$dir/lf" | head -8 | tr '\n' '|')"
}

cd "$here/export" || exit 1
# Compile once against the independent ABI snapshot before generating either header.
abi_flags="-std=c11 -pedantic-errors -Wall -Wextra -Werror"
$cc $abi_flags -Iabi-v1 -c abi_client.c -o "$dir/abi.o" || { fail "C11 ABI client"; exit 1; }
# ABI 1 is frozen for 1.x (spec/export.md): the snapshots of the clients stay as they are, and so does the number.
# A test that fails here needs ABI 2, not a new snapshot.
python3 - <<'PY' || fail "frozen ABI 1: the snapshots in tests/export or the ABI number changed"
import hashlib
want = {"abi-v1/geo.h": "8f268cff405991b0", "abi-v1/exports.inc": "307081b760a9525e", "langs/abi-v1/geo.h": "f653b64e11d11c48"}
for f, h in want.items():
    got = hashlib.sha256(open(f, "rb").read().replace(b"\r", b"")).hexdigest()[:16]
    if got != h:
        raise SystemExit(f"{f}: {got}, frozen {h}")
src = open("../../src/export.rs", encoding="utf-8").read()
if "pub const ABI_VERSION: u32 = 1;" not in src:
    raise SystemExit("src/export.rs: ABI_VERSION is not 1")
PY
for kind in static shared; do
    out=$dir/$kind
    mkdir -p "$out"
    if [ $kind = static ]; then lib=$out/libgeo.a; else lib=$out/$(shared_name geo); fi
    "$fledge" build --release --lib $kind geo.fdg -o "$lib" > "$dir/log" 2>&1 || { fail "build --lib $kind: $(head -c 800 "$dir/log")"; continue; }
    grep -q '"header":' "$dir/log" && [ -f "$out/geo.h" ] || fail "$kind: no header: $(cat "$dir/log")"
    if [ $kind = static ]; then
        link="$lib $(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")"
    else
        link="-L$out -lgeo"
        [ -z "$win" ] && link="$link -Wl,-rpath,$out"
    fi
    # The same source checks the new header too, including offsets and alignment.
    $cc $abi_flags -I"$out" -c abi_client.c -o "$out/current.o" || fail "$kind: generated C ABI layout"
    $cc "$dir/abi.o" $link -pthread -o "$out/abi" && "$out/abi" || fail "$kind: independent C11 ABI client"
    # the DLL is found next to the program on Windows
    $cc $flags -I"$out" host.c $link -pthread -o "$out/host" > "$dir/log" 2>&1 || { fail "$kind: C host does not build: $(head -c 1500 "$dir/log")"; continue; }
    check "$kind C host" "$out/host" want.txt
    $cc $flags -I"$out" calls.c $link -pthread -o "$out/calls" > "$dir/log" 2>&1 || fail "$kind: calls.c does not build: $(head -c 1500 "$dir/log")"
    check "$kind small calls" "$out/calls" want_calls.txt
    if [ -n "$cxx" ]; then
        $cxx -std=c++11 $flags -I"$out" host.cpp $link -pthread -o "$out/hostpp" > "$dir/log" 2>&1 || { fail "$kind: C++ host does not build: $(head -c 1500 "$dir/log")"; continue; }
        check "$kind C++ host" "$out/hostpp" want_cpp.txt
    else
        fail "no C++ compiler"
    fi
done
# a debug library: the same hosts give the same output (its runtime errors also go to stderr)
dbg=$dir/debug
mkdir -p "$dbg"
if "$fledge" build --lib static geo.fdg -o "$dbg/libgeo.a" > "$dir/log" 2>&1; then
    grep -q 'a debug library' "$dbg/geo.h" || fail "debug: the header does not say so"
    link="$dbg/libgeo.a $(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")"
    $cc $flags -I"$dbg" host.c $link -pthread -o "$dbg/host" > "$dir/log" 2>&1 || fail "debug: C host does not build: $(head -c 1500 "$dir/log")"
    "$dbg/host" 2> "$dbg/err" | tr -d '\r' > "$dbg/out"
    cmp -s "$dbg/out" want.txt || fail "debug C host: output differs: $(diff want.txt "$dbg/out" | head -8 | tr '\n' '|')"
    grep -q '"code":"FDG1001"' "$dbg/err" || fail "debug: runtime errors are not on stderr"
    ! grep -q FDG1031 "$dbg/err" || fail "debug: host.c uses a result that expired: $(grep -m1 FDG1031 "$dbg/err")"
    if [ -n "$cxx" ]; then
        $cxx -std=c++11 $flags -I"$dbg" stale.cpp $link -pthread -o "$dbg/stale" > "$dir/log" 2>&1 || fail "debug: stale.cpp does not build: $(head -c 1500 "$dir/log")"
        "$dbg/stale" > "$dbg/out" 2> "$dbg/err"; st=$?
        [ $st = 0 ] && grep -q '^stale: 5' "$dbg/out" && grep -q '^last result: ok' "$dbg/out" && grep -q '^kept: hello, hello, k!!' "$dbg/out" ||
            fail "debug: stale.cpp (exit $st): $(tr '\n' '|' < "$dbg/out" | head -c 1200)"
        grep -q 'greet: parameter `name` is a result of greet from 3 calls ago.*geo_keep() after greet' "$dbg/out" || fail "debug: FDG1031 message: $(grep -m1 '^str' "$dbg/out")"
        grep -q 'the ctx of a function value that C called is a result of adder' "$dbg/out" || fail "debug: stale function value not found"
        [ "$(grep -c FDG1031 "$dbg/err")" = 5 ] || fail "debug: FDG1031 is not on stderr 5 times"
        # reading an expired str: unreadable (signal) or poisoned
        out=$("$dbg/stale" read 2>&1); st=$? # in $(): no message of the shell about a signal
        [ $st = 3 ] || [ $st -gt 128 ] || fail "debug: reading an expired str: exit $st: $out"
        # the release library: the same mistake is not checked
        $cxx -std=c++11 $flags -I"$dir/static" stale.cpp "$dir/static/libgeo.a" -lm -pthread -o "$dbg/stale_rel" > "$dir/log" 2>&1 || fail "release: stale.cpp does not build: $(head -c 800 "$dir/log")"
        "$dbg/stale_rel" unchecked > "$dbg/out" 2>&1; st=$?
        [ $st = 0 ] && grep -q '^str: ok' "$dbg/out" && grep -q '^stale: 0' "$dbg/out" || fail "release: stale.cpp unchecked (exit $st): $(tr '\n' '|' < "$dbg/out")"
    fi
else
    fail "build --lib static: $(head -c 800 "$dir/log")"
fi
# a debug library with AddressSanitizer: reading an expired str is a report of ASan
if [ -z "$win" ] && [ -n "$cxx" ] && echo 'int main(void) { return 0; }' > "$dir/a.c" && $cc -fsanitize=address "$dir/a.c" -o "$dir/a" 2> /dev/null; then
    mkdir -p "$dir/asan"
    if "$fledge" build --lib static --asan large.fdg -o "$dir/asan/liblarge.a" > "$dir/log" 2>&1; then
        link="$dir/asan/liblarge.a $(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")"
        $cc -fsanitize=address -I"$dir/asan" large.c $link -pthread -o "$dir/asan/large" > "$dir/log" 2>&1 || fail "asan: large.c does not build: $(head -c 1500 "$dir/log")"
        out=$(ASAN_OPTIONS=detect_leaks=0 "$dir/asan/large" 2> "$dir/err")
        [ "$out" = 0 ] || fail "asan: large.c: $out $(grep -v '^{' "$dir/err" | head -c 800)"
    else
        fail "build --lib static --asan large.fdg: $(head -c 800 "$dir/log")"
    fi
    if "$fledge" build --lib static --asan geo.fdg -o "$dir/asan/libgeo.a" > "$dir/log" 2>&1; then
        link="$dir/asan/libgeo.a $(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")"
        $cxx -std=c++11 -fsanitize=address -I"$dir/asan" stale.cpp $link -pthread -o "$dir/asan/stale" > "$dir/log" 2>&1 || fail "asan: stale.cpp does not build: $(head -c 1500 "$dir/log")"
        ASAN_OPTIONS=detect_leaks=0 "$dir/asan/stale" > "$dir/asan/out" 2> /dev/null; st=$?
        [ $st = 0 ] && grep -q '^stale: 5' "$dir/asan/out" || fail "asan: stale.cpp (exit $st): $(tr '\n' '|' < "$dir/asan/out" | head -c 800)"
        out=$(ASAN_OPTIONS=detect_leaks=0 "$dir/asan/stale" read 2>&1)
        echo "$out" | grep -q 'AddressSanitizer: use-after-poison' || fail "asan: reading an expired str: $(echo "$out" | head -c 600)"
    else
        fail "build --lib static --asan: $(head -c 800 "$dir/log")"
    fi
fi
# --prefix: every C name of the library starts with it, so it links next to the same library without one
mkdir -p "$dir/pre"
if "$fledge" build --release --lib static --prefix g2_ geo.fdg -o "$dir/pre/libgeo.a" > "$dir/log" 2>&1; then
    grep -q 'g2_Vec3 g2_vadd(g2_Vec3 a, g2_Vec3 b);' "$dir/pre/geo.h" && grep -q 'void g2_keep(void);' "$dir/pre/geo.h" &&
        grep -q 'fl_arr_g2_Vec3;' "$dir/pre/geo.h" && grep -q 'g2_Shape_Ball = 0' "$dir/pre/geo.h" || fail "--prefix: header: $(grep -m3 'g2_' "$dir/pre/geo.h")"
    if [ -z "$win" ] && command -v nm > /dev/null; then
        n=$(nm -g "$dir/pre/libgeo.a" | grep -E ' (T|D|B|S) ' | grep -cvE ' _?g2_')
        [ "$n" = 0 ] || fail "--prefix: $n global symbols without g2_"
    fi
    printf '#include "static/geo.h"\n#include "pre/geo.h"\n#include <stdio.h>\nint main(void) {\n\tVec3 a = { 1, 2, 3 };\n\tg2_Vec3 b = { 1, 2, 3 };\n\tprintf("%%d %%d %%g\\n", add(1, 2), g2_add(3, 4), g2_vadd(b, b).z + vadd(a, a).z);\n\tif (g2_abi_version() != FLEDGE_G2_ABI_VERSION || geo_abi_version() != FLEDGE_GEO_ABI_VERSION) return 1;\n\tg2_keep();\n\tg2_thread_end();\n\treturn 0;\n}\n' > "$dir/pre.c"
    link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")
    $cc $flags -I"$dir" "$dir/pre.c" "$dir/pre/libgeo.a" "$dir/static/libgeo.a" $link -pthread -o "$dir/pre/both" > "$dir/log" 2>&1 || fail "--prefix: host of both does not build: $(head -c 1500 "$dir/log")"
    [ "$("$dir/pre/both" | tr -d '\r')" = "3 7 12" ] || fail "--prefix: both libraries: $("$dir/pre/both" 2>&1)"
else
    fail "build --prefix: $(head -c 800 "$dir/log")"
fi
# functions that only compute: short calls in a release library, with the same results as full ones
mkdir -p "$dir/light"
for how in "--release --emit-c $dir/light/light.c" ""; do
    if "$fledge" build $how --lib static light.fdg -o "$dir/light/liblight.a" > "$dir/log" 2>&1; then
        link="$dir/light/liblight.a $(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")"
        $cc $flags -I"$dir/light" light.c $link -pthread -o "$dir/light/host" > "$dir/log" 2>&1 || fail "light: C host does not build: $(head -c 1500 "$dir/log")"
        [ "$("$dir/light/host" 2> /dev/null | tr -d '\r')" = "light: ok" ] || fail "light ${how:-debug}: $("$dir/light/host" 2>&1 | head -c 800)"
    else
        fail "build light: $(head -c 800 "$dir/log")"
    fi
done
# those that call themselves or C, or take memory, have no short call
n=$(grep -c 'tn_lib_ok(); // a short call$' "$dir/light/light.c")
[ "$n" = 8 ] || fail "light: $n functions have a short call, not 8"
# @c structs: the order of C, shared with C++ structs as they are; the same layout in the JIT and interpreter
want_c=$(printf '3.0 2.5 20 0.5 8 false\n313\n4.0 1.5 true 65001 9 false true')
[ "$("$fledge" run cstruct.fdg | tr -d '\r')" = "$want_c" ] || fail "@c: fledge run: $("$fledge" run cstruct.fdg 2>&1 | head -c 400)"
[ "$("$fledge" run --interpret cstruct.fdg | tr -d '\r')" = "$want_c" ] || fail "@c: fledge run --interpret"
mkdir -p "$dir/c"
if "$fledge" build --release --lib static cstruct.fdg -o "$dir/c/libcstruct.a" > "$dir/log" 2>&1; then
    grep -q 'typedef struct Particle { bool alive; double x; int32_t id; float w; uint8_t kind; } Particle;' "$dir/c/cstruct.h" || fail "@c: header: $(grep -m1 Particle "$dir/c/cstruct.h")"
    if [ -n "$cxx" ]; then
        $cxx -std=c++11 $flags -I"$dir/c" cstruct.cpp "$dir/c/libcstruct.a" -lm -pthread -o "$dir/c/host" > "$dir/log" 2>&1 || fail "@c: C++ host does not build: $(head -c 1500 "$dir/log")"
        want_cpp=$(printf 'push_all: 3 | 0 1.5 10 1 2\nmake: 1 1.5 9 0.25 7\npair_sum: 313\nadvance: 1 4 0 11 7 0\nadvance: 2 4 0 11 7 0\nadvance: 3 4 0 11 7 1')
        [ "$("$dir/c/host" | tr -d '\r')" = "$want_cpp" ] || fail "@c: C++ host: $("$dir/c/host" 2>&1 | tr '\n' '|')"
    fi
else
    fail "build cstruct: $(head -c 800 "$dir/log")"
fi
# A call into the same library must leave the outer C text valid, including on failure.
if [ -n "$cxx" ]; then
    for mode in debug release; do
        vdir=$dir/visit-$mode
        mkdir -p "$vdir"
        opt=
        [ "$mode" = release ] && opt=--release
        if "$fledge" build $opt --lib static visit.fdg -o "$vdir/libvisit.a" > "$dir/log" 2>&1 &&
           $cxx -std=c++11 $flags -I"$vdir" visit.cpp "$vdir/libvisit.a" -lm -pthread -o "$vdir/host" >> "$dir/log" 2>&1; then
            "$vdir/host" || fail "nested C calls ($mode)"
        else
            fail "build nested C calls ($mode): $(head -c 1000 "$dir/log")"
        fi
    done
fi
# only the exported names are seen from outside of the libraries
[ -z "$win" ] && ! command -v nm > /dev/null && echo "SKIP export symbols: no nm"
if [ -z "$win" ] && command -v nm > /dev/null; then
    n=$(nm -g "$dir/static/libgeo.a" | grep -cE ' (T|D|B|S) ')
    [ "$n" = 53 ] || fail "static: $n global symbols, not 53: $(nm -g "$dir/static/libgeo.a" | grep -E ' (T|D|B|S) ' | grep -v '_\?geo_' | head -5)"
    if [ -n "$mac" ]; then n=$(nm -gU "$dir/shared/libgeo.dylib" | wc -l); else n=$(nm -D --defined-only "$dir/shared/libgeo.so" | grep -c ' T '); fi
    [ "$n" -eq 53 ] || fail "shared: $n exported symbols, not 53"
fi
# headers: strict C11 and C++11, included twice
printf '#include "geo.h"\n#include "geo.h"\nint main(void) { return add(1, 2) - 3; }\n' > "$dir/t.c"
$cc -std=c11 -Wall -Wextra -Wpedantic -Werror -I"$dir/static" -c "$dir/t.c" -o "$dir/t.o" || fail "header is not strict C11"
cp "$dir/t.c" "$dir/t.cpp"
[ -n "$cxx" ] && { $cxx -std=c++11 -Wall -Wextra -Wpedantic -Werror -I"$dir/static" -c "$dir/t.cpp" -o "$dir/t2.o" || fail "header is not strict C++11"; }

# Packing can change the alignment of Vec3 without changing its size.
# An old or edited header can also swap two fields of the same size.
printf '#pragma pack(push, 1)\n#include "geo.h"\n#pragma pack(pop)\n' > "$dir/packed.c"
sed 's/float x; float y;/float y; float x;/' "$dir/static/geo.h" > "$dir/swapped.c"
reject_layout() {
    local file=$1 pattern=$2
    shift 2
    if "$@" -I"$dir/static" -c "$dir/$file" -o "$dir/layout.o" > "$dir/log" 2>&1; then
        fail "header accepted $file"
    elif ! grep -Fq "$pattern" "$dir/log"; then
        fail "unexpected error for $file: $(head -c 800 "$dir/log")"
    fi
}
reject_layout packed.c 'FL_ALIGNOF(Vec3)' $cc -std=c11
reject_layout swapped.c 'offsetof(Vec3, x)' $cc -std=c11
if [ -n "$cxx" ]; then
    cp "$dir/packed.c" "$dir/packed.cpp"
    reject_layout packed.cpp 'FL_ALIGNOF(Vec3)' "$cxx" -std=c++11
fi

# a library of two files that uses a standard module, linked together with another Fledge library: two runtimes
# side by side
cd two || exit 1
if "$fledge" build --release --lib static main.fdg -o "$dir/libmain.a" > "$dir/log" 2>&1; then
    link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")
    $cc $flags -I"$dir" -I"$dir/static" host.c "$dir/libmain.a" "$dir/static/libgeo.a" $link -pthread -o "$dir/two" > "$dir/log" 2>&1 || fail "two: host does not build: $(head -c 1500 "$dir/log")"
    [ -f "$dir/two" ] || [ -f "$dir/two.exe" ] && check "two libraries" "$dir/two" want.txt
else
    fail "build two: $(head -c 800 "$dir/log")"
fi
# the same files still make a program with main
"$fledge" build --release main.fdg -o "$dir/twoexe" > /dev/null && [ "$("$dir/twoexe" | tr -d '\r')" = 8 ] || fail "two as a program"

# types of one name from several files: the file name goes in front in C (ma_Vec3, mb_Vec3, ea_Mode)
cd "$here/export/samename" || exit 1
for lk in "--release --lib static" "--lib static"; do
    if "$fledge" build $lk lib.fdg -o "$dir/libsame.a" > "$dir/log" 2>&1; then
        link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")
        $cc $flags -I"$dir" host.c "$dir/libsame.a" $link -pthread -o "$dir/same" > "$dir/log" 2>&1 || fail "same names ($lk): host does not build: $(head -c 1500 "$dir/log")"
        [ -f "$dir/same" ] || [ -f "$dir/same.exe" ] && check "same names ($lk)" "$dir/same" want.txt
    else
        fail "build same names ($lk): $(head -c 800 "$dir/log")"
    fi
    rm -f "$dir/same" "$dir/same.exe"
done
cd "$here/export" || exit 1

# `let` globals that the library only reads: tables, set once at the first call and read by 8 host threads; an
# initial value that fails gives each call its error (badinit); one that calls the library again through C (reenter);
# values set again after 100 errors, with tasks that read them (retry); functions that give a number (numbers),
# also one that leaves a function value in C (held); many arrays in one call and arrays as results (arrays)
for t in tables badinit reenter retry numbers held arrays; do
    cd "$here/export/$t" || exit 1
    for lk in "--release --lib static" "--lib static"; do
        if "$fledge" build $lk lib.fdg -o "$dir/lib$t.a" > "$dir/log" 2>&1; then
            link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")
            $cc $flags -I"$dir" host.c "$dir/lib$t.a" $link -pthread -o "$dir/$t" > "$dir/log" 2>&1 || fail "$t ($lk): host does not build: $(head -c 1500 "$dir/log")"
            [ -f "$dir/$t" ] || [ -f "$dir/$t.exe" ] && check "$t ($lk)" "$dir/$t" want.txt
        else
            fail "build $t ($lk): $(head -c 800 "$dir/log")"
        fi
        rm -f "$dir/$t" "$dir/$t.exe"
    done
done
cd "$here/export" || exit 1

# objects that C holds in memories of their own: release, debug (which finds a call after the end) and AddressSanitizer
for kind in release debug asan; do
    how=
    more=
    case $kind in release) how=--release ;; asan) { [ -z "$win" ] && [ -x "$dir/a" ]; } || continue; how=--asan; more=-fsanitize=address ;; esac
    mkdir -p "$dir/mem_$kind"
    "$fledge" build $how --lib static memory/lib.fdg -o "$dir/mem_$kind/liblib.a" > "$dir/log" 2>&1 || { fail "memory $kind: $(head -c 800 "$dir/log")"; continue; }
    $cc $flags $more -I"$dir/mem_$kind" memory/host.c "$dir/mem_$kind/liblib.a" -lm -pthread -o "$dir/mem_$kind/host" > "$dir/log" 2>&1 || { fail "memory $kind: the host does not build: $(head -c 1500 "$dir/log")"; continue; }
    export ASAN_OPTIONS=detect_leaks=0
    check "memory $kind" "$dir/mem_$kind/host" memory/want.txt
    if [ $kind != release ]; then
        "$dir/mem_$kind/host" stale 2>&1 | tr -d '\r' > "$dir/out"
        cmp -s "$dir/out" memory/want_stale.txt || fail "memory $kind, stale: $(tr '\n' '|' < "$dir/out" | head -c 600)"
    fi
    unset ASAN_OPTIONS
done

# errors
cd "$dir" || exit 1
err() { # file text, command, expected part of the output
    printf '%b' "$1" > e.fdg
    "$fledge" $2 e.fdg > out 2>&1
    grep -qF -e "$3" out || fail "$2 $1: $(cat out)"
}
err '@export fn f(m: {str: int}) -> int {\n\treturn 1\n}\n' check '"code":"FDG0019","message":"parameter `m` cannot cross to C'
err '@export fn f() -> [[int]] {\n\treturn []\n}\n' check 'C gets arrays of numbers, bool, value structs or str, not [[int]]'
err '@export fn f[T](x: T) -> T {\n\treturn x\n}\n' check 'a generic function cannot be exported'
err '@export(a, b) fn f() {\n}\n' check '@export takes at most one C name'
err '@export(e_abi_version) fn f() {\n}\n' 'build --lib static' 'is also a function of the library itself'
err '@export(tn_x) fn f() {\n}\n' check 'belong to the Fledge runtime'
err '@export(g) fn f() {\n}\n@export fn g() {\n}\n' check 'the C name `g` is exported twice'
err 'struct P {\n\tx: int\n}\nfn h(p: P) {\n\tp.x = 1\n}\n@export fn f(ps: [P]) {\n}\n' check 'the items of [P] are not in place'
err 'struct Q {\n\tname: str\n}\n@export fn f(q: Q) {\n}\n' check 'field `name` of struct Q is str'
err '@export fn f(g: fn([str]) -> int) {\n}\n' check 'a function value for C takes and gives'
err 'enum E { A(int), B }\n@export fn f(e: E) {\n}\n' check 'not E'
err '@export fn f(x: [int]?) {\n}\n' check 'a `T?` parameter is a pointer in C'
err '@exprt fn f() {\n}\n' check 'there is no attribute @exprt'
err '@export fn f() {\n}\n' 'check --lib static' '--lib works only with build'
err '@export fn f() {\n}\n' 'build --release --lib static --asan' '--asan makes a debug library'
err '@export fn f() {\n}\n' 'build --release --lib static --prefix fl_x' '--prefix takes the start of a C name'
err '@export fn f() {\n}\n' 'build --release --prefix g_' '--prefix and --asan work only with build --lib'
err 'var count = 0\n\n@export fn f() -> int {\n\tcount += 1\n\treturn count\n}\n' check '"code":"FDG0019","message":"a library may have `let` globals that it only reads, such as tables, which are set at its first call; `count` is a `var`'
err 'let T = [1, 2]\n\n@export fn f() -> int {\n\treturn T[1]\n}\n' check '{"ok":true}'
err '@c struct Q {\n\tname: str\n}\n' check '"code":"FDG0019","message":"a @c struct is laid out as in C, but field `name` of struct Q is str'
err 'struct In {\n\tn: int\n}\nfn bump(i: In) {\n\ti.n = 2\n}\n@c struct Q {\n\ti: In\n}\n' check 'field `i` of struct Q is In (a struct whose fields are changed somewhere is no value)'
err '@c fn f() {\n}\n' check '@c stands before a struct'
err '@c(x) struct Q {\n\tn: int\n}\n' check '@c stands before a struct, without arguments'
err '@export fn f() {\n}\n' 'build --release --lib dll' '--lib takes static or shared'
err 'fn main() {\n}\n' 'build --release --lib static' 'this program has no `@export fn`'
err 'var n = 0\n@export fn f() -> int {\n\tn += 1\n\treturn n\n}\n' 'build --release --lib static' '`n` is a `var`, is changed'
err '@export(e_init) fn f() {\n}\n' 'build --release --lib shared' 'also a function of the library itself'
exit $bad
