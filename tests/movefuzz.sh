#!/bin/bash
# Random programs that replace, move, share and cut nodes of linked structures in long loops (tools/movefuzz.py): `run`,
# `build --release` and the C under ASan and UBSan must print what the interpreter prints.
# Usage: tests/movefuzz.sh [fledge]; MOVEFUZZ_SECONDS=1800 for a long run (default 20 s), MOVEFUZZ_SEED, MOVEFUZZ_JOBS.
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
python3 tools/movefuzz.py --fledge "$fledge" --asan --seconds "${MOVEFUZZ_SECONDS:-20}" --jobs "${MOVEFUZZ_JOBS:-4}" --seed "${MOVEFUZZ_SEED:-$RANDOM}" --out "$out" || {
    for f in "$out"/*.fdg; do [ -f "$f" ] && { echo "--- $f"; cat "$f"; }; done
    echo "FAIL movefuzz: a program differs from the interpreter (above)"
    exit 1
}
