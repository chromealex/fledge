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
bad=0
while IFS='|' read -r src args input want mark; do
    src=$(echo $src); args=$(echo $args); input=$(echo $input); want=$(echo $want); mark=$(echo $mark)
    args=${args//@/bench/public/} # @path: a file under bench/public
    case "$src" in '' | '#'*) continue ;; esac
    [ "$mark" = full ] && [ -z "$full" ] && continue
    in=/dev/null; [ "$input" = - ] || in=bench/public/$input
    exe=$tmp/$(basename "$src" .fdg)
    for mode in run interpret build release; do
        case $mode in
            run) "$fledge" run "bench/public/$src" $args <"$in" >"$tmp/out" 2>"$tmp/err" ;;
            interpret) "$fledge" run --interpret "bench/public/$src" $args <"$in" >"$tmp/out" 2>"$tmp/err" ;;
            build | release)
                flag=; [ $mode = release ] && flag=--release
                "$fledge" build $flag "bench/public/$src" -o "$exe" >"$tmp/err" 2>&1 && "$exe" $args <"$in" >"$tmp/out" 2>>"$tmp/err" ;;
        esac
        if [ $? -ne 0 ]; then
            echo "FAIL $src ($mode): $(head -c 400 "$tmp/err")"; bad=1
        elif ! cmp -s "$tmp/out" "bench/public/$want"; then
            echo "FAIL $src ($mode): output differs from $want"; bad=1
        fi
    done
done < bench/public/tests.txt
[ $bad = 0 ] && echo "public: all ports give the expected output in all modes"
exit $bad
