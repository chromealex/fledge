#!/bin/bash
# Fuzzes the ranges that let the backends leave out checks (tools/rangefuzz.py): random functions with loops near the
# ends of int, in the interpreter, `fledge build` and `build --release`, must print the same and stop with the same
# error. Usage: tests/rangefuzz.sh [fledge]; RANGEFUZZ_SECONDS=1800 for a long run (default 20 s), RANGEFUZZ_SEED.
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
python3 tools/rangefuzz.py --fledge "$fledge" --seconds "${RANGEFUZZ_SECONDS:-20}" --jobs 4 --seed "${RANGEFUZZ_SEED:-$RANDOM}" --out "$out" || {
    for f in "$out"/*.fdg; do [ -f "$f" ] && { echo "--- $f"; cat "$f"; }; done
    echo "FAIL rangefuzz: a program differs between the modes (above)"
    exit 1
}
