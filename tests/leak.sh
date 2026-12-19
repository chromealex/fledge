#!/bin/bash
# The long leak test (tests/leak/leak.py) in short: its programs start and work in each mode, and its rule tells a
# leak from memory that stays level. The real run takes hours and is started by hand.
# Usage: tests/leak.sh [path to fledge]
root=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$root/target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
python3 - "$root/tests/leak" <<'PY' || bad=1
import random, sys
sys.path.insert(0, sys.argv[1])
from leak import grows

random.seed(1)
level = [20000 + random.randint(0, 3000) for _ in range(230)]
cases = [
    ("level", level, False),
    ("single peaks", [x + 90000 * (i % 37 == 0) for i, x in enumerate(level)], False),
    ("a cache that fills once", [x + min(i * 400, 20000) for i, x in enumerate(level)], False),
    ("a little each minute", [x + i * 20 for i, x in enumerate(level)], True),
    ("much each minute", [x + i * 2000 for i, x in enumerate(level)], True),
    ("steps, as arrays that double", [20000 + 4096 * (i // 40) for i in range(230)], True),
]
bad = [n for n, kb, leak in cases if (grows(kb) is not None) != leak]
if bad:
    print("FAIL the rule is wrong for:", bad, [grows(kb) for _, kb, _ in cases])
sys.exit(bool(bad))
PY
python3 "$root/tests/leak/leak.py" "$fledge" "$dir" --start || bad=1
[ $bad = 0 ] && echo "leak test: programs and rule are fine"
exit $bad
