#!/bin/bash
# Tests of the standard modules on system C libraries (sqlite, postgres, zip, crypto): tests/data/*_test.fdg,
# through test, run, build and build --release, like tests/ok. A file whose library is not installed is skipped
# with a message, so machines without libsqlite3, libpq, libzip or libsodium still pass.
# Usage: tests/data.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
for f in tests/data/*_test.fdg; do
    out=$("$fledge" test "$f" 2>&1)
    if grep -q 'FDG0009\|was not found' <<<"$out"; then
        echo "SKIP $f: $(grep -o 'C library `[a-z0-9_]*`[^;]*' <<<"$out" | head -1)"
        continue
    fi
    if grep -q '"skipped"' <<<"$out" || grep -q 'SKIP:' <<<"$out"; then
        echo "SKIP $f: $(grep -o 'SKIP:[^"]*' <<<"$out" | head -1)"
    fi
    grep -q '"ok":true' <<<"$out" || { fail "test $f: $out"; continue; }
    python3 tools/tests_to_main.py "$f" "$tmp/all.fdg"
    "$fledge" run "$tmp/all.fdg" >"$tmp/run" 2>&1 || fail "run $f: $(cat "$tmp/run")"
    for mode in "" --release; do
        if "$fledge" build $mode "$tmp/all.fdg" -o "$tmp/all" >"$tmp/log" 2>&1; then
            "$tmp/all" >"$tmp/out" 2>&1 || fail "build $mode $f: $(cat "$tmp/out")"
            cmp -s "$tmp/run" "$tmp/out" || fail "build $mode $f: output differs from run"
        else
            fail "build $mode $f: $(head -c 600 "$tmp/log")"
        fi
    done
done
exit $bad
