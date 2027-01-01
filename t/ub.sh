#!/bin/bash
# each program: the report of UBSan with its source line, then ASan and UBSan without the check of function types against `fledge run`
f=$1; p=$2; n=$(basename $p .fdg); w=$(mktemp -d); cd $w
python3 - "$p" <<'PY'
import sys
m, *r = open(sys.argv[1]).read().split("//// FILE ")
open("p.fdg", "w").write(m)
for x in r:
    n, _, t = x.partition("\n"); open(n.strip(), "w").write(t)
PY
p=$w/p.fdg
export UBSAN_OPTIONS=print_stacktrace=1:halt_on_error=1 ASAN_OPTIONS=detect_leaks=0
$f build --release --contracts=all --emit-c a.c $p -o bx > /dev/null 2>&1 || { echo "$n does not build"; exit; }
c() { clang -O1 -g -fwrapv -fno-math-errno -ffp-contract=off -w "$@" -fno-sanitize-recover=all -fno-omit-frame-pointer a.c -o b -lm -pthread -lz -lsodium; }
timeout 300 $f run $p > jit 2> jerr; rj=$?
c -fsanitize=address,undefined; timeout 300 ./b > o1 2> e1; r1=$?
l=$(grep -m1 -oE 'a\.c:[0-9]+:[0-9]+: runtime error' e1 | cut -d: -f2)
echo "$n ALL rc $r1 | $(grep -m1 -o 'runtime error:.*' e1 | sed 's/0x[0-9a-f]*/P/g' | cut -c1-120) | $([ -n "$l" ] && sed -n "${l}p" a.c | cut -c1-90)"
c -fsanitize=address,undefined -fno-sanitize=function; timeout 300 ./b > o2 2> e2; r2=$?
same=DIFFERS; cmp -s jit o2 && [ $rj = $r2 ] && same=same
echo "$n REST rc $r2 jit $rj $same $(grep -m1 -E 'runtime error: |ERROR: AddressSanitizer' e2 | cut -c1-200)"
[ $same = same ] || diff jit o2 | head -6 | cut -c1-200 | sed "s/^/$n    /"
