#!/bin/bash
# Makes the libfledge.a to give to C programs from the one cargo builds: on macOS its objects become one, with the
# functions in the order of tools/fledge.order, so that compiling a script touches fewer pages of the host's code
# (bench/embed, game.fdg in the interpreter: 6.3 -> 4.x MB peak memory). Elsewhere a copy. tools/dist.sh --embed
# packs what it makes; bench/embed measures it.
# Usage: tools/embed_lib.sh [IN, default target/release/libfledge.a] OUT
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -eq 1 ] && set -- "$root/target/release/libfledge.a" "$1"
in=$(cd "$(dirname "$1")" && pwd)/$(basename "$1") out=$2
case "$(uname -s)" in
    Darwin)
        [ -f "$root/tools/fledge.order" ] || { cp "$in" "$out"; exit 0; }
        tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
        # members of the same name would overwrite each other when taken out
        [ -z "$(ar t "$in" | sort | uniq -d)" ] || { echo "embed_lib: members of the same name in $in, kept as it is" >&2; cp "$in" "$out"; exit 0; }
        (cd "$tmp" && ar x "$in")
        arch=$(lipo -archs "$(ls "$tmp"/*.o | head -1)" 2>/dev/null || uname -m)
        ld -r -arch "$arch" -order_file "$root/tools/fledge.order" -o "$tmp/fledge.o" "$tmp"/*.o 2> "$tmp/log" || { cat "$tmp/log" >&2; exit 1; }
        rm -f "$out" && ar rcs "$out" "$tmp/fledge.o" ;;
    *) [ "$in" -ef "$out" ] || cp "$in" "$out" ;;
esac
