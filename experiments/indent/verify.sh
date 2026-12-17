#!/bin/bash
# braces -> indent -> braces on every .fdg file; then `fledge check`/`fledge test` on the round-tripped copies.
set -e
cd "$(dirname "$0")/../.."
F=${FLEDGE:-$PWD/target/release/fledge}
FILES=$(find tests bench std experiments/indent/corpus -name '*.fdg' | sort)
python3 experiments/indent/convert.py roundtrip $FILES
T=$(mktemp -d)
for f in $FILES; do
  mkdir -p "$T/$(dirname $f)"
  python3 experiments/indent/convert.py to-indent "$f" -o "$T/$f.ind"
  python3 experiments/indent/convert.py to-braces "$T/$f.ind" -o "$T/$f"
  cmp -s "$f" "$T/$f" || { echo "differs: $f"; exit 1; }
done
# data files some tests read
cp -R tests/modules/shop/data "$T/tests/modules/shop/" 2>/dev/null || true
ok=0; bad=0
# the same JSON from check and test as the original (a few tests are meant to fail)
for f in $(cd "$T" && ls tests/ok/*.fdg experiments/indent/corpus/main.fdg tests/modules/*/main.fdg); do
  a=$(cd "$(dirname $f)" && "$F" check "$(basename $f)"; "$F" test "$(basename $f)"; true)
  b=$(cd "$T/$(dirname $f)" && "$F" check "$(basename $f)"; "$F" test "$(basename $f)"; true)
  if [ "$a" = "$b" ] && [ -n "$a" ]; then ok=$((ok+1)); else echo "FAIL $f"; bad=$((bad+1)); fi
done
echo "check/test on round-tripped files: $ok ok, $bad failed"
rm -rf "$T"
[ $bad = 0 ]
