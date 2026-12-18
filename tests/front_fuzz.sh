#!/bin/bash
# Inputs that once made the front end panic (found by tools/difffuzz/parsefuzz.py): `fledge check`, `fmt --check`
# and `outline` must report errors on them, never panic or hang.
# Usage: tests/front_fuzz.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=$(realpath "${1:-$here/../target/release/fledge}")
bad=0
for f in "$here"/fuzz/front/*.in; do
    for cmd in check "fmt --check" outline; do
        out=$("$fledge" $cmd "$f" 2>&1)
        rc=$?
        if [ $rc -gt 2 ] || echo "$out" | grep -q 'panicked at'; then
            echo "FAIL $cmd ${f##*/}: exit $rc: $(echo "$out" | head -3)"
            bad=1
        fi
    done
done
[ $bad = 0 ] && echo "front end fuzz inputs: ok"
exit $bad
