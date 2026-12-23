#!/bin/bash
# `checked` and `unchecked` (spec/numbers.md, src/wrap.rs): every operator on the edges of every type, computed by
# tests/modes.py, gives the same text in every mode, and what must stop does, with the same message and line. Then
# where a mode holds (text, not calls), what is evaluated once, and that a wrapped value gets every check that any int
# gets: as index, slice bound, loop bound, size, divisor and small item, also with the address sanitizer.
# Usage: tests/modes.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")" && pwd)
. "$here/lib/skip.sh"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
modes="run vm tree build release"
make() {
	"$fledge" build "$1.fdg" -o "$1.build" >log 2>&1 || fail "build $1: $(head -c 600 log)"
	"$fledge" build --release "$1.fdg" -o "$1.release" >log 2>&1 || fail "build --release $1: $(head -c 600 log)"
}
go() {
	local mode=$1 f=$2; shift 2
	case $mode in
		run) "$fledge" run "$f.fdg" "$@" ;;
		vm) "$fledge" run --interpret "$f.fdg" "$@" ;;
		tree) FLEDGE_TREE=1 "$fledge" run --interpret "$f.fdg" "$@" ;;
		*) "./$f.$mode" "$@" ;;
	esac 2>&1 | tr -d '\r'
}
same() { cmp -s "$1" "$2" || fail "$3 (- wanted, + got): $(diff -U0 "$1" "$2" | grep '^[-+][^-+]' | head -8)"; }
# an error as code, line and message
short() { sed -E 's/.*"code":"(FDG[0-9]+)","message":"(.*)",("at":"|"line":)([0-9]+).*/\1 \4 \2/'; }

python3 "$here/modes.py" . || exit 1
make table
make stops
for m in $modes; do
	go $m table > out; same table.want out "table, $m"
	while read -r name _; do echo "$name $(go $m stops "$name" | short | tr '\n' ' ' | sed 's/ $//')"; done < stops.want > out
	same stops.want out "stops, $m"
done

# the same table in WebAssembly and in a library
if ! command -v wasmtime > /dev/null; then echo "SKIP modes wasm: no wasmtime"
else
	out=$("$fledge" build --target wasm32-wasi table.fdg -o table.wasm 2>&1)
	if grep -q "no wasi-sdk found" <<<"$out" && [ -z "$WASI_SDK_PATH" ]; then echo "SKIP modes wasm: no wasi-sdk"
	else
		wasmtime run table.wasm > out 2>&1; same table.want out "table, wasm"
		"$fledge" build --target wasm32-wasi stops.fdg -o stops.wasm > log 2>&1 || fail "stops, wasm: $(head -c 300 log)"
		while read -r name _; do echo "$name $(wasmtime run stops.wasm "$name" 2>&1 | short | tr '\n' ' ' | sed 's/ $//')"; done < stops.want > out
		same stops.want out "stops, wasm"
	fi
fi
sed 's/^fn main()/@export fn everything()/' table.fdg > t.fdg
cat >> t.fdg <<'FLEDGE'
@export fn product(a: long, b: long) -> long {
	return checked(a*b)
}
@export fn after(i: int) -> int {
	let xs = [1, 2]
	return xs[unchecked(i+1)]
}
FLEDGE
cat > host.c <<'C'
#include "t.h"
#include <stdio.h>
int main(void) {
    everything();
    printf("%lld %d\n", (long long)product(3000000000, -3000000000), after(0));
    product(4000000000, 4000000000);
    printf("%s\n", t_error());
    after(2147483647);
    printf("%s\n", t_error());
}
C
{ cat table.want; echo "-9000000000000000000 2"; echo "FDG1017 long overflow: the result does not fit in 64 bits"; echo "FDG1001 index -2147483648 is out of range for length 2"; } > want
if "$fledge" build --release --lib static t.fdg -o libt.a > log 2>&1 && "${CC:-cc}" host.c libt.a $(python3 -c 'import json; print(" ".join(json.load(open("log"))["link"]))') -o host 2> log; then
	./host | tr -d '\r' | sed -E 's/.*"code":"(FDG[0-9]+)","message":"([^"]*)".*/\1 \2/' > out; same want out "a library"
else fail "library: $(head -c 400 log)"; fi

# where a mode holds, and what is evaluated once and in which order
cat > where.fdg <<'FLEDGE'
fn plus(a: int, b: int) -> int {
	return a+b
}
fn inner[T: num](a: T, b: T) -> T {
	return unchecked(a+b)
}
fn say(s: str, v: int) -> int {
	print(s)
	return v
}
struct P { x: int, xs: [int], q: [u8] }
struct Cell { n: int }
value struct V { a: int, b: int }
struct Holds { v: V }
fn pick(p: P) -> P {
	print("pick")
	return p
}
fn limit(x: int) -> int
requires x < 2000000000
{
	return x
}
var total = 2147483647
var names = ["a"]
fn bump() -> int {
	total = 5
	return 1
}
fn top() -> int {
	return 2147483647
}
fn run(f: fn(int) -> int, x: int) -> int {
	return f(x)
}
fn main() {
	let m = top()
	// the innermost one wins, and a text counts as inside
	unchecked {
		print($"{m+1} {m+m*2}")
		let big = 9223372036854775807+long(m-m)
		checked {
			print(unchecked(big+1))
		}
		print(inner(m, 1))
	}
	print(unchecked($"{m+1}"))
	// in brackets an int stays an int, also where a long is wanted; in a block it is computed as a long, as always
	let w: long = unchecked(m*2)
	print(w)
	unchecked {
		let l: long = m*2
		print(l)
	}
	let w2 = unchecked(m*2)
	print(w2)
	let q = long(1)<<40
	print($"{long((unchecked(m+m)))} {i128(unchecked(m+m))} {i128(unchecked(q*q))} {u128(unchecked(u64(q)*u64(q)))}")
	// brackets around brackets
	print($"{(unchecked(m+1))} {((unchecked((m+1)))+1)} {unchecked(unchecked(m+1)-1)}")
	// function values written inside are inside
	let f: fn(int) -> int = unchecked(x => x+1)
	print(run(f, m))
	print(unchecked(map([m], x => x+m))[0])
	// the place of `op=` is evaluated once, before the right side
	let p = P { x: m, xs: [m, m], q: [250] }
	unchecked {
		pick(p).xs[say("index", 1)] += say("right", 1)
		pick(p).x += say("right", 2)
		p.q[say("index", 0)] += say("right", 10)
		p.xs[0]++
		total += bump()
	}
	print($"{p.x} {p.xs[0]} {p.xs[1]} {p.q[0]} {total}")
	let cells = [Cell { n: m }]
	let vs = [V { a: m, b: 1 }]
	var h = Holds { v: V { a: m, b: 2 } }
	var v = V { a: m, b: 3 }
	let counts: {str: int} = { "k": m }
	unchecked {
		cells[say("c", 0)].n += 1
		vs[say("v", 0)].a += say("by", 1)
		h.v.a -= -1
		v.a *= 2
		counts["k"] += 2
	}
	print($"{cells[0].n} {vs[0].a} {vs[0].b} {h.v.a} {v.a} {counts["k"]}")
	// a contract never follows a mode
	unchecked {
		print(limit(m+1) < 0)
	}
	// loops count past the end of an int
	var n = m-2
	var steps = 0
	unchecked {
		while n > 0 {
			n++
			steps++
		}
	}
	print($"{n} {steps}")
	// words only before `{` and `(`
	let checked = 3
	var unchecked = checked+1
	unchecked += checked
	print($"{checked} {unchecked}")
	let big: i128 = 170141183460469231731687303715884105727
	print(unchecked(big+1))
	print(unchecked(long(big)))
	// conditions on a wrapped value
	if unchecked(m+1) > 0 { print("wrong") } else { print("negative") }
	let small = unchecked(m+1)
	if small >= 0 { print("wrong") }
	print(small/2)
}
FLEDGE
cat > where.want <<'E2'
-2147483648 2147483645
-9223372036854775808
-2147483648
-2147483648
-2
4294967294
-2
-2 -2 0 0
-2147483648 -2147483647 2147483647
-2147483648
-2
pick
index
right
pick
right
index
right
-2147483647 -2147483648 -2147483648 4 -2147483648
c
v
by
-2147483648 -2147483648 1 -2147483648 -2 -2147483647
true
-2147483648 3
3 7
-170141183460469231731687303715884105728
-1
negative
-1073741824
E2
make where
for m in $modes; do go $m where > out; same where.want out "where, $m"; done

# `x op= y` where y changes what x is made of, or either stops: as without a mode, in an int and in a u8
cat > order.txt <<'FLEDGE'
struct C { n: int, u: u8 }
struct P { c: C }
fn say(s: str, v: int) -> int {
	print(s)
	return v
}
fn grow(xs: [int]) -> int {
	for i in 0..1000 { push(xs, i) }
	xs[0] = 100
	return 1
}
fn swap(p: P) -> int {
	p.c = C { n: 50, u: 7 }
	return 1
}
fn cut(xs: [int]) -> int {
	while len(xs) > 0 { let x = pop(xs) }
	return 1
}
fn setm(m: {str: int}) -> int {
	m["k"] = 70
	return 1
}
fn main() {
	let w = args()[0]
	let xs = [1, 2, 3]
	let us: [u8] = [1, 2]
	let m: {str: int} = { "k": 1 }
	let p = P { c: C { n: 1, u: 1 } }
	var i = 0
	BLOCK {
		match w {
			"range" => { xs[say("i", 9)] += say("r", 1) }
			"urange" => { us[say("i", 9)] += say("r", 1) }
			"neg" => { xs[say("i", -1)] *= say("r", 1) }
			"key" => { m["zz"] += say("r", 1) }
			"grow" => { xs[0] += grow(xs) }
			"cut" => { xs[2] += cut(xs) }
			"swap" => { p.c.n += swap(p) }
			"swapu" => { p.c.u += swap(p) }
			"map" => { m["k"] += setm(m) }
			"stop" => { xs[1] += 1/(len(xs)-3) }
			"ustop" => { us[len(w)] += 1/(len(xs)-3) }
			"var" => {
				i += say("r", 5)
				i -= i
				i *= 3
				i += i+xs[i]
			}
			"inc" => {
				xs[say("i", 2)]++
				us[say("i", 1)]--
				p.c.n++
			}
			_ => print("?")
		}
	}
	print(len(xs))
	if len(xs) > 1 { print($"{xs[0]} {xs[1]}") }
	print($"{us[0]} {us[1]} {m["k"]} {p.c.n} {p.c.u} {i}")
}
FLEDGE
for w in plain unchecked checked; do sed "s/BLOCK/${w/plain/if true}/" order.txt > "order_$w.fdg"; make "order_$w"; done
for c in range urange neg key grow cut swap swapu map stop ustop var inc; do
	go run order_plain $c > want
	for w in plain unchecked checked; do for m in $modes; do go $m "order_$w" $c > out; same want out "order $c, $w, $m"; done; done
done

# global variables, small items, threads, locks, optional values and value structs
cat > more.fdg <<'FLEDGE'
var g = unchecked(2147483647+1)
let h: [int] = [unchecked(2147483647*3), 2]
const K = unchecked(-(-2147483647-1))
struct V { a: int, n: u8 }
value struct W { a: int, b: int }
fn big() -> int { return 2147483647 }
fn sum(xs: [int]) -> int {
	var s = 0
	for x in xs { unchecked { s += x } }
	return s
}
fn main() {
	print($"{g} {h[0]} {K}")
	if unchecked(2147483647+1) < 0 { print("neg") }
	let m = big()
	let out = array(8, m)
	let us: [u8] = array(8, 250)
	unchecked {
		parallel for i in 0..8 {
			out[i] += i+1
			us[i] += i*2
		}
	}
	print(join(map(out, x => str(x)), ","))
	print(join(map(us, x => str(x)), ","))
	let mu = mutex(m)
	lock mu as v {
		unchecked { v += 1 }
		print(v)
	}
	let t = spawn sum([m, m, m])
	print(wait(t))
	let ws = [W { a: m, b: 1 }]
	let mp: {str: [W]} = { "x": ws }
	unchecked {
		mp["x"][0].a += 2
		for w in ws { print(w.a) }
	}
	var i = ivec2(m, 1)
	unchecked {
		i.x += 1
		i.y = i.x*2+i.y
	}
	print($"{i.x} {i.y}")
	let x: int? = unchecked(m+1)
	print(x ?? 0)
	let r = match m { 0 => 1, _ => unchecked(m*m) }
	print(r)
	let fs = unchecked([m+1, m+2])
	print(fs[1])
	let sv = unchecked(V { a: m+1, n: m })
	print($"{sv.a} {sv.n}")
	var big2: u64 = 0
	unchecked { big2 -= u64(1) }
	print(big2)
}
FLEDGE
cat > more.want <<'E2'
-2147483648 2147483645 -2147483648
neg
-2147483648,-2147483647,-2147483646,-2147483645,-2147483644,-2147483643,-2147483642,-2147483641
250,252,254,0,2,4,6,8
-2147483648
2147483645
-2147483647
-2147483648 1
-2147483648
1
-2147483647
-2147483648 255
18446744073709551615
E2
make more
for m in $modes; do go $m more > out; same more.want out "more, $m"; done

# a mode does not reach into a called function
cat > call.fdg <<'FLEDGE'
fn plus(a: int, b: int) -> int {
	return a+b
}
fn main() {
	print(unchecked(plus(2147483647, len(args())+1)))
}
FLEDGE
make call
for m in $modes; do [ "$(go $m call | short)" = "FDG1017 2 int overflow: the result does not fit in 32 bits; use long" ] || fail "call, $m: $(go $m call)"; done

# wrapped values get every check: case, then the output or the code
cat > uses.fdg <<'FLEDGE'
fn sum_to(xs: [int], from: int, n: int) -> int {
	var s = 0
	for i in from..n {
		s += xs[unchecked(i+2147483647)]
	}
	return s
}
fn grid(xs: [int], n: int, rows: int) -> int {
	var s = 0
	for i in 0..rows {
		for j in 0..4 {
			s += xs[unchecked(i*n+j)]
		}
	}
	return s
}
fn back(xs: [int], k: int) -> int {
	var s = 0
	for i in 0..len(xs) {
		unchecked {
			s += xs[i*k]
			xs[i*k] = s
		}
	}
	return s
}
fn stride(xs: [int], start: int, last: int, by: int, offset: int) -> int {
	var i = start
	while i<=last {
		xs[i-offset] = i
		i += by
	}
	return i
}
fn main() {
	let a = args()
	let m = 2147483647-len(a)+1
	let xs = [1, 2, 3, 4]
	match a[0] {
		"index" => print(xs[unchecked(m+1)])
		"store" => {
			xs[unchecked(m+1)] = 1
		}
		"var" => {
			var i = m
			unchecked { i++ }
			print(xs[i])
		}
		"let" => {
			let i = unchecked(m+3)
			if i < 4 { print(xs[i]) }
		}
		"while" => {
			var i = m-1
			var n = 0
			while i != 3 {
				unchecked { i++ }
				n += xs[i&3]
				if i < 0 { print(xs[i+len(a)]) }
			}
			print(n)
		}
		"stride" => print(stride(xs, m, m, 1, m))
		"overshoot" => print(stride(xs, m-1, m-1, 2, m-1))
		"past" => print(stride(xs, 0, 4, 2, 0))
		"backward" => print(stride(xs, 0, 1, -1, 0))
		"offset" => print(stride(xs, m, m, 1, -1))
		"loop" => print(sum_to(xs, 0, 4))
		"loop1" => print(sum_to(xs, 1, 3))
		"grid" => print(grid(xs, m, 3))
		"back" => print(back(xs, m))
		"slice" => print(len(slice(xs, 0, unchecked(m+1))))
		"slice2" => print(len(xs[unchecked(m+1)..2]))
		"text" => print("abc"[unchecked(m+2)])
		"size" => print(len(array(unchecked(m+1), 0)))
		"bound" => {
			var n = 0
			for i in 0..unchecked(m+1) { n++ }
			print(n)
		}
		"bound2" => {
			var n = 0
			for i in unchecked(m+1)..unchecked(m+4) { n += i&1 }
			print(n)
		}
		"shift" => print($"{1<<unchecked(m+3)} {unchecked(m+1)>>31}")
		"zero" => print(5/unchecked((m+1)*2))
		"rem" => print(5%unchecked((m+1)*2))
		"least" => print(unchecked(m+1)/unchecked(m*m-2))
		"min" => print(unchecked((m+1)/-1))
		"abs" => print(xs[unchecked(abs(m+1))])
		"int" => print(xs[unchecked(int(long(m)+1))])
		"u8" => {
			let b: [u8] = [0]
			unchecked { b[0] = m+45 }
			print(b[0])
			b[0] = unchecked(m+45)
		}
		"insert" => insert(xs, unchecked(m+1), 1)
		// m and a length are positive, so without the wrap the sum would be too, and need no check here
		"neg" => {
			let i = unchecked(m+len(a))
			print(-i)
		}
		"less" => {
			let i = unchecked(m+len(a))
			print(i-1)
		}
		"abs2" => {
			let i = unchecked(m+len(a))
			print(abs(i))
		}
		// the innermost one wins
		"inner" => {
			let big = 9223372036854775807-long(len(a))+1
			checked {
				print(unchecked(big+1))
				unchecked {
					print(big+1)
					checked { print(big+1) }
				}
			}
		}
		"inner2" => unchecked { print(checked(m+1)) }
		"max" => print(xs[max(unchecked(m+1), -1)])
		_ => print("?")
	}
}
FLEDGE
cat > uses.want <<'E2'
index FDG1001
store FDG1001
var FDG1001
let FDG1001
while FDG1001
stride FDG1017
overshoot FDG1017
past FDG1001
backward FDG1001
offset FDG1017
loop FDG1001
loop1 FDG1001
grid FDG1001
back FDG1001
slice FDG1006
slice2 FDG1006
text FDG1001
size FDG1005
bound 0
bound2 1
shift 4 -1
zero FDG1002
rem FDG1002
least FDG1003
min FDG1003
abs FDG1001
int FDG1001
u8 44 FDG1017
insert FDG1001
neg FDG1017
less FDG1017
abs2 FDG1017
inner -9223372036854775808 -9223372036854775808 FDG1017
inner2 FDG1017
max FDG1001
E2
make uses
asan=
if cc_takes "${CC:-cc}" -fsanitize=address; then
	"$fledge" build --release --emit-c uses.c uses.fdg -o uses.x >log 2>&1 && "${CC:-cc}" -O1 -g -fwrapv -fno-math-errno -w -fsanitize=address uses.c -o uses.asan -lm -lpthread 2>log && asan=asan || fail "asan: $(head -c 600 log)"
else echo "SKIP modes sanitizer: no ASan here"; fi
for m in $modes $asan; do
	while read -r name _; do echo "$name $(ASAN_OPTIONS=detect_leaks=0 go $m uses "$name" | sed -E 's/.*"code":"(FDG[0-9]+)".*/\1/' | head -3 | tr '\n' ' ' | sed 's/ $//')"; done < uses.want > out
	same uses.want out "uses, $m"
done

# compile errors, and warnings of lint
code() { printf '%s\n' "$2" > e.fdg; "$fledge" "${3:-check}" e.fdg 2>&1 | grep -q "$1" || fail "no $1 for: $2 -- $("$fledge" "${3:-check}" e.fdg 2>&1 | head -c 300)"; }
none() { printf '%s\n' "$2" > e.fdg; "$fledge" "${3:-check}" e.fdg 2>&1 | grep -q "$1" && fail "$1 for: $2"; }
code 'allow' 'const A: long = checked(9223372036854775807+1)
fn main() { print(A) }'
code 'allow' 'const A: u64 = checked(0-1)
fn main() { print(A) }'
code 'does not fit in int' 'const A = 2147483647+1
fn main() { print(A) }'
printf 'const A = unchecked(2147483647+1)\nconst B = unchecked(-A)\nconst C = unchecked(65536*65536+A*3)\nfn main() { print($"{A} {B} {C}") }\n' > e.fdg
[ "$("$fledge" run e.fdg 2>&1)" = "-2147483648 -2147483648 -2147483648" ] || fail "constants: $("$fledge" run e.fdg 2>&1)"
for x in 'fn checked(a: int) -> int { return a }' 'struct unchecked { a: int }' 'enum checked { A }'; do
	code 'word of the language' "$x
fn main() { print(1) }"
done
code 'FDG0011' 'fn main() {
	var s: long = 0
	checked {
		parallel for i in 0..10 { s += i }
	}
	print(s)
}'
printf 'fn main() {\n\tvar s: long = 9223372036854775807\n\tunchecked {\n\t\tparallel for i in 0..1000 { s += i }\n\t}\n\tprint(s)\n}\n' > e.fdg
for t in 1 8; do [ "$(FLEDGE_THREADS=$t "$fledge" run e.fdg 2>&1)" = -9223372036854276309 ] || fail "parallel sum: $("$fledge" run e.fdg 2>&1)"; done
gpu='@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [int]) {
	out[int(id.x)] = next(int(id.x))
}
fn next(n: int) -> int {
	return MODE(n+1)
}
fn main() { print(next(1)) }'
printf '%s\n' "${gpu/MODE/checked}" > e.fdg
"$fledge" shader --target wgsl e.fdg -o e.wgsl 2>&1 | grep -q FDG0013 || fail "checked on the GPU: $("$fledge" shader --target wgsl e.fdg -o e.wgsl 2>&1 | head -c 300)"
for m in unchecked ""; do
	printf '%s\n' "${gpu/MODE/$m}" > e.fdg
	"$fledge" shader --target wgsl e.fdg -o "e$m.wgsl" > log 2>&1 || fail "shader: $(head -c 300 log)"
done
same e.wgsl eunchecked.wgsl "unchecked on the GPU"
code FDG2111 'fn main() { print(unchecked(long(len(args()))*2)) }' lint
code FDG2111 'fn main() { print(checked(len(args())*2)) }' lint
none FDG2111 'fn main() { print(unchecked(len(args())*2)) }' lint
none FDG2005 'fn main() {
	var t = 0
	for i in 0..3000 { unchecked { t += 1000000 } }
	print(t)
}'
# a loop that a break or continue may end early: the sum is not known (tools/rangefuzz.py found this one)
none FDG2005 'fn main() {
	var n = 0
	for i in -2147483648..3 {
		n += 1
		if n > 36 { break }
	}
	print(n)
}'
none FDG2005 'fn main() {
	var n = 0
	for i in 0..3000 {
		if i > 2 { continue }
		n += 1000000
	}
	print(n)
}'
code FDG2005 'fn main() {
	var n = 0
	for i in 0..3000 {
		n += 1000000
		for j in 0..3 { if j > 1 { break } }
	}
	print(n)
}'
none FDG2106 'fn main() {
	for i in 0..len(args()) { if unchecked(i+2147483647) > 0 { print(i) } }
}' lint

# the formatter keeps them, and formats its own output to the same
cat > fmt.fdg <<'FLEDGE'
fn main() {
	unchecked { checked { print( unchecked( 1+2 ) ) } }
	checked {
	unchecked {
	print(1)
	}
	}
}
FLEDGE
"$fledge" fmt fmt.fdg > /dev/null 2>&1; cp fmt.fdg once.fdg; "$fledge" fmt fmt.fdg > /dev/null 2>&1; same once.fdg fmt.fdg fmt
"$fledge" run fmt.fdg > out 2>&1; printf '3\n1\n' > want; same want out "formatted"

# an int sum of products has no check left in the loop
cat > dot.fdg <<'FLEDGE'
fn dot(a: [int], b: [int]) -> int {
	var s = 0
	for i in 0..len(a) {
		unchecked { s += a[i]*b[i] }
	}
	return s
}
fn main() {
	print(dot(array(1000, 70000), array(1000, 70000)))
}
FLEDGE
"$fledge" build --release --emit-c dot.c dot.fdg -o dot.x > log 2>&1 || fail "dot: $(head -c 300 log)"
sed -n '/fl_dot\|dot(/,/^}/p' dot.c | grep -q "_overflow" && fail "a check for an overflow is left in dot"
[ "$(go run dot | short)" = "$(python3 -c 'v=70000*70000*1000; print((v+2**31)%2**32-2**31)')" ] || fail "dot: $(go run dot)"
# a warning in the program (FDG2004) leaves the modes in place: before 23 Dec it turned `unchecked` off
cat > warned.fdg <<'FLEDGE'
value struct V {
	x: int
}
fn lost() {
	var v = V { x: 1 }
	v.x = 2
}
fn main() {
	var h = 2147483600 + len(args())
	unchecked { h = h + 100 }
	print(h)
}
FLEDGE
"$fledge" check warned.fdg | grep -q FDG2004 || fail "warned: no FDG2004 to test with"
make warned
for m in $modes; do
	[ "$(go $m warned | tail -1)" = -2147483596 ] || fail "unchecked with a warning, $m: $(go $m warned)"
done
[ $bad = 0 ] && echo "modes: all passed"
exit $bad
