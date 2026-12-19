#!/bin/bash
# int products that a loop does not change may be computed before it (src/clif.rs), but an overflow still stops the
# program at the round that has it: the same output before it, error and line as the interpreter, and no error when
# the product is never reached.
# Usage: tests/int_mul.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > p.fdg <<'FLEDGE'
fn inner(a: [int], n: int, rounds: int, rows: int) -> int {
	var s = 0
	for i in 0..rows {
		print($"row {i}")
		for j in 0..rounds {
			s += a[(i*n+j)&7]
		}
	}
	return s
}
fn after(n: int, i: int, rounds: int) -> int {
	var s = 0
	for j in 0..rounds {
		print($"round {j}")
		if j == 2 {
			s += i*n&3
		}
	}
	return s
}
fn called(n: int, i: int, j: int) -> int {
	return (i*n&7)+j
}
fn calls(n: int, i: int, rounds: int) -> int {
	var s = 0
	for j in 0..rounds {
		print($"call {j}")
		s += called(n, i, j)
	}
	return s
}
fn waits(n: int, i: int, rounds: int) -> int {
	var s = 0
	var j = 0
	while j < rounds {
		print($"while {j}")
		s += i*n&1
		j += 1
	}
	return s
}
fn writes(a: [int], n: int, i: int, rounds: int) -> int {
	for j in 0..rounds {
		a[j&7] = j+50
		print(a[j&7])
		a[j&7] = i*n
	}
	return a[0]
}
fn fails(n: int, i: int, s: str) -> int! {
	var t = 0
	for j in 0..3 {
		let k = number(s)?
		t += i*n&1
		t += k
	}
	return t
}
fn either(n: int, i: int, s: str) -> int {
	return fails(n, i, s) ?? -1
}
fn squares(n: int, rounds: int) -> int {
	var s = 0
	for j in 0..rounds {
		s = (s+n*n)&1023
	}
	return s
}
fn number(s: str) -> int! {
	if !is_int(s) {
		fail("no number")
	}
	return int(s)
}
fn main() {
	let w = args()[0]
	let n = int(args()[1])
	let i = int(args()[2])
	let rounds = int(args()[3])
	let a = [1, 2, 3, 4, 5, 6, 7, 8]
	print("start")
	if w == "inner" {
		print(inner(a, n, rounds, i))
	} else if w == "after" {
		print(after(n, i, rounds))
	} else if w == "calls" {
		print(calls(n, i, rounds))
	} else if w == "waits" {
		print(waits(n, i, rounds))
	} else if w == "writes" {
		print(writes(a, n, i, rounds))
	} else if w == "bad" {
		print(either(n, i, "x"))
	} else if w == "good" {
		print(either(n, i, "7"))
	} else {
		print(squares(n, rounds))
	}
	print("end")
}
FLEDGE
for mode in "" --release; do "$fledge" build $mode p.fdg -o "b$mode" > log 2>&1 || { cat log; echo "FAIL build $mode"; exit 1; }; done
[ -f b ] || [ -f b.exe ] || { echo "FAIL no program"; exit 1; }
seen=0
# arguments: function, n, i, rounds; then 1 when an overflow must stop the program, 0 when not; the line of the
# error, and how many lines the program prints before it
while read -r w n i rounds stops line lines; do
	seen=$((seen + 1))
	"$fledge" run --interpret p.fdg "$w" "$n" "$i" "$rounds" > want 2> want2; code=$?
	if [ "$stops" = 1 ]; then
		[ $code = 101 ] && cat want want2 | grep -q '"code":"FDG1017".*"at":"\?'"$line"'\b' || fail "interpreter, $w $n $i $rounds: exit $code, $(cat want want2)"
		[ "$(cat want want2 | grep -vc '"code"')" = "$lines" ] || fail "interpreter, $w $n $i $rounds: $(cat want)"
	else
		[ $code = 0 ] && [ "$(tail -1 want | tr -d '\r')" = end ] || fail "interpreter, $w $n $i $rounds: exit $code, $(cat want want2)"
	fi
	for mode in run b b--release; do
		if [ $mode = run ]; then "$fledge" run p.fdg "$w" "$n" "$i" "$rounds" > out 2> out2; else "./$mode" "$w" "$n" "$i" "$rounds" > out 2> out2; fi
		[ $? = $code ] && cmp -s want out && cmp -s want2 out2 || fail "$mode $w $n $i $rounds: $(cat out out2), not $(cat want want2)"
	done
done <<'CASES'
inner 2147483647 3 0 0
inner 1073741824 4 5 1 6 4
inner 2147483647 2 1 0
inner 2147483647 2 2 1 6 3
inner 2147483647 3 1 1 6 4
inner -2147483648 2 4 0
inner -2147483648 3 4 1 6 4
inner -1073741824 3 4 0
inner 46341 46342 1 1 6 46343
after 65536 32768 2 0
after 65536 32768 3 1 16 4
after 65536 32767 9 0
after -65536 32768 9 0
after -65536 32769 9 1 16 4
calls 65536 32768 0 0
calls 65536 32768 4 1 22 2
calls 46340 46340 4 0
calls 46341 46341 4 1 22 2
waits 65536 32768 0 0
waits 65536 32768 4 1 37 2
waits -1 -2147483648 0 0
waits -1 -2147483648 1 1 37 2
waits 1 -2147483648 2 0
writes 65536 32768 0 0
writes 65536 32768 9 1 46 2
writes 65536 32767 9 0
bad 65536 32768 0 0
good 65536 32768 0 1 54 1
good 65536 32767 0 0
squares 46340 0 100 0
squares 46341 0 0 0
squares 46341 0 1 1 65 1
squares -46341 0 1 1 65 1
CASES
[ $seen = 33 ] || fail "only $seen cases"
[ $bad = 0 ] && echo "int_mul tests passed"
exit $bad
