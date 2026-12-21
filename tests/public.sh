#!/bin/bash
# The Fledge ports of the public benchmark suites (bench/public/tests.txt) with small inputs, in all four modes:
# fledge run, run --interpret, build, build --release. Each must print the expected output byte for byte.
# Usage: tests/public.sh [fledge] [--full]   --full: also the lines marked `full` (official sizes, slow)
cd "$(dirname "$0")/.." || exit 1
fledge=target/release/fledge
full=
for a in "$@"; do
    case "$a" in --full) full=1 ;; *) fledge=$a ;; esac
done
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP public: ports use POSIX write() and Homebrew/apt libraries"; exit 0 ;; esac
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
jobs_max=${PUBLIC_JOBS:-4} # ports run side by side, each in its own directory
one() { # src args input want
    local src=$1 args=$2 input=$3 want=$4 d=$tmp/$5 in=/dev/null mode flag
    mkdir -p "$d"
    [ "$input" = - ] || in=bench/public/$input
    local exe=$d/$(basename "$src" .fdg)
    for mode in run interpret build release; do
        case $mode in
            run) "$fledge" run "bench/public/$src" $args <"$in" >"$d/out" 2>"$d/err" ;;
            interpret) "$fledge" run --interpret "bench/public/$src" $args <"$in" >"$d/out" 2>"$d/err" ;;
            build | release)
                flag=; [ $mode = release ] && flag=--release
                "$fledge" build $flag "bench/public/$src" -o "$exe" >"$d/err" 2>&1 && "$exe" $args <"$in" >"$d/out" 2>>"$d/err" ;;
        esac
        if [ $? -ne 0 ]; then
            echo "FAIL $src ($mode): $(head -c 400 "$d/err")" >>"$tmp/fail"
        elif ! cmp -s "$d/out" "bench/public/$want"; then
            echo "FAIL $src ($mode): output differs from $want" >>"$tmp/fail"
        fi
    done
}
# Check undo at every depth, including the last free row.
"$fledge" test bench/public/plb2/fdg/sudoku.fdg || exit 1
# Compare tree hits against a full scan on incomplete trees and duplicate starts.
"$fledge" test bench/public/plb2/fdg/bedcov.fdg || exit 1
"$fledge" test bench/public/awfy/fdg/mandelbrot.fdg || exit 1
"$fledge" test bench/public/awfy/fdg/sieve.fdg || exit 1
"$fledge" test bench/public/awfy/fdg/bounce.fdg || exit 1
n=0
while IFS='|' read -r src args input want mark; do
    src=$(echo $src); args=$(echo $args); input=$(echo $input); want=$(echo $want); mark=$(echo $mark)
    args=${args//@/bench/public/} # @path: a file under bench/public
    case "$src" in '' | '#'*) continue ;; esac
    [ "$mark" = full ] && [ -z "$full" ] && continue
    n=$((n + 1))
    one "$src" "$args" "$input" "$want" $n &
    while [ "$(jobs -r | wc -l)" -ge "$jobs_max" ]; do sleep 0.2; done
done < bench/public/tests.txt
wait
bad=0
[ -s "$tmp/fail" ] && { cat "$tmp/fail"; bad=1; }
[ $bad = 0 ] && echo "public: all ports give the expected output in all modes"
exit $bad
