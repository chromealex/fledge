#!/bin/bash
# Measures public suites, one task (one row group of a table) per call of the machine-wide job slots, then writes
# the tables. By default each call takes the benchmark slot (../../../job --bench: alone on the machine);
# UNDER_LOAD=1 uses an ordinary slot instead, for suites measured while other jobs run (their tables say so).
# Usage: [UNDER_LOAD=1] bench/public/measure_all.sh [suite...]
cd "$(dirname "$0")" || exit 1
job=$(cd ../../.. && pwd)/job
export PATH=$HOME/.cargo/bin:$PATH
mode=--bench
[ -n "$UNDER_LOAD" ] && mode=
suites=${*:-clbg plb2 kostya hanabi awfy techempower}
for s in $suites; do
	if [ "$s" = techempower ]; then
		(cd techempower && "$job" $mode python3 -I bench.py measure 5 && python3 -I bench.py tables)
		continue
	fi
	tasks=$(cd "$s" && python3 -I -c 'import sys; sys.argv=["x"]; sys.path[:0]=[".", ".."]; import bench; print(" ".join(bench.TASKS))')
	for t in $tasks; do
		(cd "$s" && "$job" $mode nice -n 0 python3 -I bench.py measure 5 "$t")
	done
	(cd "$s" && python3 -I bench.py tables)
done
