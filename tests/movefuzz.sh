#!/bin/bash
# Random programs that replace, move, share and cut nodes of linked structures in long loops (tools/movefuzz.py): `run`,
# `build --release` and the C under ASan and UBSan must print what the interpreter prints.
# Usage: tests/movefuzz.sh [fledge]; MOVEFUZZ_SECONDS=1800 for a long run (default 20 s), MOVEFUZZ_SEED, MOVEFUZZ_JOBS.
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
. tests/lib/skip.sh
how=--asan
cc_takes clang -fsanitize=address,undefined || { echo "SKIP movefuzz sanitizers: no clang with ASan here"; how=--release; }
python3 tools/movefuzz.py --fledge "$fledge" $how --seconds "${MOVEFUZZ_SECONDS:-20}" --jobs "${MOVEFUZZ_JOBS:-4}" --seed "${MOVEFUZZ_SEED:-$RANDOM}" --out "$out" > "$out/log" || {
    for f in "$out"/*.fdg; do [ -f "$f" ] && { echo "--- $f"; cat "$f"; }; done
    echo "FAIL movefuzz: programs that differ from the interpreter (above), and how: $(sed 's/.*[/\\]//' "$out/log" | head -5 | tr '\n' ' ')"
    exit 1
}
cat "$out/log"
