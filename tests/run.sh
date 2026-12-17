#!/bin/bash
# Runs every test: files in tests/ok through all modes, then the shell tests.
# Usage: tests/run.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
for f in tests/ok/*.fledge; do
    out=$("$fledge" test "$f") || fail "test $f: $out"
    python3 tools/tests_to_main.py "$f" "$tmp/all.fledge"
    "$fledge" run "$tmp/all.fledge" >"$tmp/run" 2>&1 || fail "run $f: $(cat "$tmp/run")"
    for mode in "" --release; do
        if "$fledge" build $mode "$tmp/all.fledge" -o "$tmp/all" >"$tmp/log" 2>&1; then
            "$tmp/all" >"$tmp/out" 2>&1 || fail "build $mode $f: $(cat "$tmp/out")"
            cmp -s "$tmp/run" "$tmp/out" || fail "build $mode $f: output differs from run"
        else
            fail "build $mode $f: $(head -c 600 "$tmp/log")"
        fi
    done
done
for s in tests/*.sh; do
    [ "$s" = tests/run.sh ] || bash "$s" "$fledge" >"$tmp/log" 2>&1 || fail "$s: $(tail -5 "$tmp/log")"
done
[ $bad = 0 ] && echo "all tests passed"
exit $bad
