#!/bin/bash
# `@export fn` and `fledge build --release --lib`: C and C++ hosts (tests/export) link the static and the shared
# library and check every type mapping, callbacks, errors, memory rules and threads; then the errors of FDG0019.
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
    # the DLL is found next to the program on Windows
    $cc $flags -I"$out" host.c $link -pthread -o "$out/host" > "$dir/log" 2>&1 || { fail "$kind: C host does not build: $(head -c 1500 "$dir/log")"; continue; }
    check "$kind C host" "$out/host" want.txt
    if [ -n "$cxx" ]; then
        $cxx -std=c++11 $flags -I"$out" host.cpp $link -pthread -o "$out/hostpp" > "$dir/log" 2>&1 || { fail "$kind: C++ host does not build: $(head -c 1500 "$dir/log")"; continue; }
        check "$kind C++ host" "$out/hostpp" want_cpp.txt
    else
        fail "no C++ compiler"
    fi
done
# only the exported names are seen from outside of the libraries
if [ -z "$win" ] && command -v nm > /dev/null; then
    n=$(nm -g "$dir/static/libgeo.a" | grep -cE ' (T|D|B|S) ')
    [ "$n" = 49 ] || fail "static: $n global symbols, not 49: $(nm -g "$dir/static/libgeo.a" | grep -E ' (T|D|B|S) ' | grep -v '_\?geo_' | head -5)"
    if [ -n "$mac" ]; then n=$(nm -gU "$dir/shared/libgeo.dylib" | wc -l); else n=$(nm -D --defined-only "$dir/shared/libgeo.so" | grep -c ' T '); fi
    [ "$n" -eq 49 ] || fail "shared: $n exported symbols, not 49"
fi
# headers: strict C11 and C++11, included twice
printf '#include "geo.h"\n#include "geo.h"\nint main(void) { return add(1, 2) - 3; }\n' > "$dir/t.c"
$cc -std=c11 -Wall -Wextra -Wpedantic -Werror -I"$dir/static" -c "$dir/t.c" -o "$dir/t.o" || fail "header is not strict C11"
cp "$dir/t.c" "$dir/t.cpp"
[ -n "$cxx" ] && { $cxx -std=c++11 -Wall -Wextra -Wpedantic -Werror -I"$dir/static" -c "$dir/t.cpp" -o "$dir/t2.o" || fail "header is not strict C++11"; }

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
err '@export(tn_x) fn f() {\n}\n' check 'belong to the Fledge runtime'
err '@export(g) fn f() {\n}\n@export fn g() {\n}\n' check 'the C name `g` is exported twice'
err 'struct P {\n\tx: int\n}\nfn h(p: P) {\n\tp.x = 1\n}\n@export fn f(ps: [P]) {\n}\n' check 'the items of [P] are not in place'
err 'struct Q {\n\tname: str\n}\n@export fn f(q: Q) {\n}\n' check 'field `name` of struct Q is str'
err '@export fn f(g: fn([int]) -> int) {\n}\n' check 'a function value for C takes and gives'
err 'enum E { A(int), B }\n@export fn f(e: E) {\n}\n' check 'not E'
err '@export fn f(x: [int]?) {\n}\n' check 'a `T?` parameter is a pointer in C'
err '@exprt fn f() {\n}\n' check 'there is no attribute @exprt'
err '@export fn f() {\n}\n' 'build --lib static' '--lib works only with build --release'
err '@export fn f() {\n}\n' 'build --release --lib dll' '--lib takes static or shared'
err 'fn main() {\n}\n' 'build --release --lib static' 'this program has no `@export fn`'
err '@export(e_init) fn f() {\n}\n' 'build --release --lib shared' 'also a function of the library itself'
exit $bad
