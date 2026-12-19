#!/bin/bash
# Inputs that once made the front end panic (found by tools/difffuzz/parsefuzz.py): `fledge check`, `fmt --check`
# and `outline` must report errors on them, never panic or hang. Sessions of `fledge lsp` (tests/fuzz/lsp/*.jsonl,
# found by tools/difffuzz/lspfuzz.py, one JSON-RPC body per line) must not make the server panic.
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
for f in "$here"/fuzz/lsp/*.jsonl; do
    out=$(python3 "$here/../tools/difffuzz/lspfuzz.py" --replay "$f" --fledge "$fledge" 2>&1) || { echo "FAIL lsp ${f##*/}: $(echo "$out" | grep -m1 -A1 panicked)"; bad=1; }
done
# the fix for a template with an unclosed `${` keeps all of its text (it lost the last character)
t=$(mktemp -d)
printf 'fn main() {\n\tlet xy = 1\n\tprint(`a${xy`)\n}\n' > "$t/t.fdg"
out=$("$fledge" check "$t/t.fdg" 2>&1)
case $out in *'"replace_with":"$\"a{xy}\""'*) ;; *) echo "FAIL fix of an unclosed template: $out"; bad=1 ;; esac
rm -rf "$t"
[ $bad = 0 ] && echo "front end fuzz inputs: ok"
exit $bad
