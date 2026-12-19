#!/bin/bash
# The same source gives the same binary, byte for byte, and the same output: each program is built twice, in two
# folders of different depth and with an empty build cache of its own each time, so that neither paths, times, the
# order of a hash map nor the cache can show in the result. Not `build -g`: debug information has the folder of the
# source, and on macOS the linker writes the times of object files into it.
# Usage: tests/determinism.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
a=$dir/a b=$dir/b/deeper/folder
mkdir -p "$a" "$b"
export FLEDGE_THREADS=8
exe=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; esac
# builds p.fdg in folder $1 with the options that follow; FLEDGE_CACHE=off: without the build cache
build() {
    local d=$1; shift
    rm -f "$d/p$exe"
    (cd "$d" && FLEDGE_CACHE=off "$fledge" build "$@" p.fdg -o "p$exe" >log 2>&1) || fail "build $* $name: $(head -c 400 "$d/log")"
}
for f in "$here"/ok/{parallel,thread_values,generics,lambdas,values,maps,strings,errors,std_collections,json_generics}.fdg "$here"/semantics/order.fdg; do
    name=${f##*/}
    case $f in */ok/*) python3 "$here/../tools/tests_to_main.py" "$f" "$a/p.fdg" ;; *) cp "$f" "$a/p.fdg" ;; esac
    cp "$a/p.fdg" "$b/p.fdg"
    for mode in "" --release; do
        build "$a" $mode
        build "$b" $mode
        cmp "$a/p$exe" "$b/p$exe" >"$dir/cmp" 2>&1 || fail "build $mode $name: two builds differ: $(cat "$dir/cmp")"
    done
    for d in "$a" "$b"; do (cd "$d" && FLEDGE_CACHE=off "$fledge" build --release --emit-c p.c p.fdg -o "p$exe" >/dev/null 2>&1); done
    cmp -s "$a/p.c" "$b/p.c" || fail "--emit-c $name: $(diff "$a/p.c" "$b/p.c" | head -4)"
    "$a/p$exe" >"$dir/out1" 2>&1
    "$a/p$exe" >"$dir/out2" 2>&1
    cmp -s "$dir/out1" "$dir/out2" || fail "$name: two runs differ"
done
[ $bad = 0 ] && echo "determinism: all passed"
exit $bad
