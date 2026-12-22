#!/bin/bash
# Long arrays of numbers are sorted in place (tn_sort_place in src/runtime.c): many shapes of data, with one thread and
# several. shapes.txt is what the sort with a second array printed. The 80 MB of big.fdg must not need a second array.
fledge=$(cd "$(dirname "${1:-target/release/fledge}")" && pwd)/$(basename "${1:-target/release/fledge}")
cd "$(dirname "$0")/sort_place" || exit 1
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
fail=0
"$fledge" build --release shapes.fdg -o "$dir/shapes" > "$dir/log" || { cat "$dir/log"; echo "FAIL sort_place: build"; exit 1; }
for t in 1 3 4 13; do
	FLEDGE_THREADS=$t "$dir/shapes" | tr -d '\r' | cmp -s - shapes.txt || { echo "FAIL sort_place: $t threads"; fail=1; }
done
"$fledge" run shapes.fdg | tr -d '\r' | cmp -s - shapes.txt || { echo "FAIL sort_place: run"; fail=1; }
if [ "$(uname)" = Darwin ]; then
	"$fledge" build --release big.fdg -o "$dir/big" > "$dir/log" || { cat "$dir/log"; exit 1; }
	for t in 4 8; do
		mb=$(FLEDGE_THREADS=$t /usr/bin/time -l "$dir/big" 2>&1 | awk '/maximum resident/{print int($1/1048576)}')
		[ "$mb" -lt 110 ] || { echo "FAIL sort_place: 80 MB of numbers took $mb MB with $t threads"; fail=1; }
	done
fi
[ $fail = 0 ] && echo "sort_place: ok"
exit $fail
