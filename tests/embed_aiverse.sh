#!/bin/bash
# Ports of AIVERSE Lua scripts to embedded Fledge (tests/embed/aiverse): each host runs its port on a scenario, in
# the interpreter and as machine code, and must print what tests/embed/aiverse/NAME.out holds. When lua5.5 and the
# AIVERSE repository are there (AIVERSE=path), the original Lua script runs on the same scenario too, and the
# outputs must agree: the port does what the script does.
# Usage: tests/embed_aiverse.sh [path to fledge]; libfledge.a is next to it.
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP embed_aiverse: coroutines and machine code are tested on Unix"; exit 0 ;; esac
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
src=$root/tests/embed/aiverse
aiverse=${AIVERSE:-$HOME/Projects/AIVERSE}
libs="-lm -lpthread"
[ "$(uname)" = Linux ] && libs="$libs -ldl"
# run a command for at most $1 seconds: a hang fails the test instead of holding a job slot
limit() {
    local secs=$1; shift
    "$@" & local pid=$!
    ( sleep "$secs"; kill -9 $pid 2>/dev/null && echo "FAIL timeout after ${secs}s: $*" >&2 ) & local guard=$!
    wait $pid; local r=$?
    kill $guard 2>/dev/null; wait $guard 2>/dev/null
    return $r
}
bad=0
for t in victory bounty; do
    cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$src/$t.c" "$lib" $libs -o "$dir/$t" || { echo "FAIL build $t"; bad=1; continue; }
    for mode in "" jit; do
        limit 60 "$dir/$t" "$src" $mode > "$dir/$t.$mode.out" 2>&1
        diff -q "$src/$t.out" "$dir/$t.$mode.out" > /dev/null || { echo "FAIL $t ${mode:-interp}"; diff "$src/$t.out" "$dir/$t.$mode.out" | head -8 | sed "s/^/FAIL | /"; bad=1; }
    done
done
# the original scripts, when they are there
lua=$(command -v lua5.5 || command -v lua)
if [ -z "$lua" ]; then
    echo "SKIP embed_aiverse against the Lua scripts: no lua"
elif [ ! -d "$aiverse" ]; then
    echo "SKIP embed_aiverse against the Lua scripts: no AIVERSE repository (AIVERSE=path)"
else
    for t in victory:engine/game/lua/victory.lua bounty:tests/checksums/games/lua_lab/scripts/bounty.lua; do
        name=${t%%:*}
        [ -f "$aiverse/${t#*:}" ] || { echo "SKIP embed_aiverse $name: this AIVERSE has no ${t#*:}"; continue; }
        "$lua" "$src/${name}_lua.lua" "$aiverse/${t#*:}" "$src/$name.txt" > "$dir/$name.lua.out" 2>&1
        diff -q "$src/$name.out" "$dir/$name.lua.out" > /dev/null || { echo "FAIL $name: the port differs from the Lua script"; diff "$src/$name.out" "$dir/$name.lua.out" | head -8 | sed "s/^/FAIL | /"; bad=1; }
    done
fi
[ $bad = 0 ] && echo "embed_aiverse: ok"
exit $bad
