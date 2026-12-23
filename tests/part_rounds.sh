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
# and a part that keeps little does not hold a large chunk that another left (bench/parallel ptree, 8 threads: 87 MB; 137
# when loans took any chunk of up to 1 MB). The threads share the work a little differently each time: the best of 3
"$fledge" build --release ../../bench/parallel/fledge/ptree.fdg -o "$dir/ptree" > "$dir/log" || { cat "$dir/log"; echo "FAIL part_rounds: build of ptree"; exit 1; }
mb=$(for i in 1 2 3; do FLEDGE_THREADS=8 /usr/bin/time -l "$dir/ptree" 20 2>&1 | awk '/maximum resident/{print int($1/1048576)}'; done | sort -n | head -1)
[ "$mb" -lt 110 ] || { echo "FAIL part_rounds: ptree $mb MB"; exit 1; }
echo "part_rounds: ok"
