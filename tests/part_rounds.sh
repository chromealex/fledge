#!/bin/bash
# A loop in a part of `parallel for` that keeps something uses the memory again that its rounds gave back
# (tn_alloc_slow in src/runtime.c): 1,600 trees of 2 MB, a few of them alive at a time.
fledge=$(cd "$(dirname "${1:-target/release/fledge}")" && pwd)/$(basename "${1:-target/release/fledge}")
cd "$(dirname "$0")/part_rounds" || exit 1
[ "$(uname)" = Darwin ] || { echo "part_rounds: only measured on macOS"; exit 0; }
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
"$fledge" build --release rounds.fdg -o "$dir/rounds" > "$dir/log" || { cat "$dir/log"; echo "FAIL part_rounds: build"; exit 1; }
mb=$(FLEDGE_THREADS=4 /usr/bin/time -l "$dir/rounds" 2>&1 | awk '/maximum resident/{print int($1/1048576)}')
[ "$mb" -lt 80 ] || { echo "FAIL part_rounds: $mb MB"; exit 1; }
echo "part_rounds: ok"
