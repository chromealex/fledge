#!/bin/bash
# Every program of the repo outside tests/ and std/ (which have tests of their own) compiles: examples/, the programs
# of the documentation and of the benchmarks, tools. Only `fledge check`: nothing runs.
# Usage: tests/examples.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
# Files that cannot compile by themselves, and why. One that does compile must leave the list.
skip() {
    case "$1" in
    tools/vk_head.fdg) echo "the start of std/vk.fdg, tools/vkgen.py writes the rest" ;;
    tools/gl_head.fdg) echo "the start of std/gl.fdg, tools/glgen.py writes the rest" ;;
    tools/site/examples/7_compile_error.fdg) echo "shows a compile error and its fix on /play" ;;
    bench/embed/game.fdg) echo "calls functions that its host program registers" ;;
    esac
}
bad=0 n=0
while read -r f; do
    [ -f "$f" ] || continue # deleted, not yet committed
    n=$((n + 1)) why=$(skip "$f")
    if out=$("$fledge" check "$f" 2>&1); then
        [ -z "$why" ] || { echo "FAIL $f compiles: take it off the list in tests/examples.sh"; bad=1; }
    elif [ -n "$why" ]; then
        echo "SKIP $f: $why"; n=$((n - 1))
    else
        echo "FAIL $f: $(head -c 600 <<<"$out")"
        bad=1
    fi
done < <(git ls-files '*.fdg' | grep -v '^tests/\|^std/')
[ $n -gt 50 ] || { echo "FAIL only $n programs found"; bad=1; }
[ $bad = 0 ] && echo "examples: $n programs compile"
exit $bad
