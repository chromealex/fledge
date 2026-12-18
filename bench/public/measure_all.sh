#!/bin/bash
# Measures every public suite, one task (one row group of a table) per call of the machine-wide benchmark slot
# (../../../job --bench: runs alone on the machine), then writes the tables. Usage: bench/public/measure_all.sh [suite...]
cd "$(dirname "$0")" || exit 1
job=$(cd ../../.. && pwd)/job
export PATH=$HOME/.cargo/bin:$PATH
suites=${*:-clbg plb2 kostya hanabi awfy techempower}
for s in $suites; do
	if [ "$s" = techempower ]; then
		"$job" --bench python3 -I techempower/bench.py measure 5 && python3 -I techempower/bench.py tables
		continue
	fi
	tasks=$(cd "$s" && python3 -I -c 'import sys; sys.argv=["x"]; sys.path[:0]=[".", ".."]; import bench; print(" ".join(bench.TASKS))')
	for t in $tasks; do
		(cd "$s" && "$job" --bench nice -n 0 python3 -I bench.py measure 5 "$t")
	done
	(cd "$s" && python3 -I bench.py tables)
done
