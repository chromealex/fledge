#!/bin/bash
# Globals (spec/globals.md): several files in all four modes, and the errors.
# Usage: tests/globals.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > world.fdg <<'FLEDGE'
var frame = 0
var _secret = 5
let names = ["a", "b"]
var cache: {str: str} = {}
fn tick() -> int {
	frame += 1
	cache[str(frame)] = "frame " + str(frame)
	return frame + _secret
}
FLEDGE
cat > m.fdg <<'FLEDGE'
use world
var start = world.frame + 10
fn main() {
	world.tick()
	world.frame += 5
	// a long loop that keeps a little in a global
	var last = ""
	for i in 0..200000 {
		let s = "line " + str(i)
		if i % 50000 == 0 {
			world.cache[s] = s
		}
		last = s
	}
	print($"{world.frame} {start} {world.tick()} {len(world.names)} {len(world.cache)} {last}")
}
FLEDGE
want="6 10 12 2 6 line 199999"
[ "$("$fledge" run m.fdg)" = "$want" ] || fail "run: $("$fledge" run m.fdg)"
[ "$("$fledge" run --interpret m.fdg)" = "$want" ] || fail "interpret"
for mode in "" --release; do
	"$fledge" build $mode m.fdg -o m >/dev/null || fail "build $mode"
	[ "$(./m)" = "$want" ] || fail "build $mode: $(./m)"
done
# a `let` that the program only reads, also in a called function: parallel code and tasks may read it (constant in src/check/global.rs)
cat > t.fdg <<'FLEDGE'
fn squares() -> [int] {
	var t: [int] = []
	for i in 0..1000 {
		push(t, i*i)
	}
	return t
}
let SQ = squares()
let NAMES = ["a", "bb"]
fn sq(i: int) -> long {
	return long(SQ[i])+long(len(NAMES[i%2]))
}
fn main() {
	let out: [long] = array(1000, 0)
	var total: long = 0
	parallel for i in 0..1000 {
		out[i] = sq(i)
		total += long(len(SQ))
	}
	let t = spawn sq(7)
	print($"{sum(out)} {total} {wait(t)}")
}
FLEDGE
want="332835000 1000000 51"
[ "$("$fledge" run t.fdg)" = "$want" ] || fail "constant let, run: $("$fledge" run t.fdg 2>&1)"
[ "$("$fledge" run --interpret t.fdg)" = "$want" ] || fail "constant let, interpret: $("$fledge" run --interpret t.fdg 2>&1)"
for mode in "" --release; do
	"$fledge" build $mode t.fdg -o t >/dev/null || fail "constant let, build $mode"
	[ "$(./t)" = "$want" ] || fail "constant let, build $mode: $(./t)"
done
# a test that fails leaves a task that reads globals: it is over before the next test sets them again
cat > again.fdg <<'FLEDGE'
fn squares() -> [int] { return map(range(0, 20000), i => i*i%1000) }
let SQ = squares()
let NAMES = map(range(0, 20000), i => "text number "+str(i))
fn read(rounds: int) -> int {
	var wrong = 0
	for r in 0..rounds {
		for i in 0..20000 {
			if SQ[i]!=i*i%1000||NAMES[i]!="text number "+str(i) { wrong += 1 }
		}
	}
	return wrong
}
fn watch() { if read(30)>0 { print("WRONG") } }
test "first" {
	spawn watch()
	assert len(SQ)==1
}
test "second" {
	spawn watch()
	assert len(SQ)==2
}
test "third" { assert wait(spawn read(3))==0 }
FLEDGE
for mode in "" --interpret; do
	out=$("$fledge" test $mode again.fdg 2>&1)
	grep -q '"passed":1,"failed":2' <<<"$out" && ! grep -q WRONG <<<"$out" || fail "globals set again, $mode: $(head -c 600 <<<"$out")"
done
python3 "$here/globals_forms.py" "$fledge" || bad=1
err() {
	printf '%s\n' "$3" > e.fdg
	out=$("$fledge" check e.fdg)
	grep -q "\"$1\",\"message\":\"[^\"]*$2" <<<"$out" || fail "$1 for: $3: $out"
}
err FDG0020 "is read before it is set" $'var a = b + 1\nvar b = 2\nfn main() {}'
err FDG0020 "is read before it is set" $'var a = f()\nvar b = 2\nfn f() -> int {\n\treturn b\n}\nfn main() {}'
err FDG0020 "itself" $'var z = z + 1\nfn main() {}'
err FDG0007 "declare it with .var." $'let k = 1\nfn main() {\n\tk = 2\n}'
err FDG0012 "parallel code uses the global .xs." $'var xs: [int] = []\nfn add(i: int) {\n\tpush(xs, i)\n}\nfn main() {\n\tparallel for i in 0..10 {\n\t\tadd(i)\n\t}\n}'
# the same with a warning (FDG2004) in the program: before 23 Dec a warning left the check out
err FDG0012 "parallel code uses the global .xs." $'value struct V {\n\tx: int\n}\nfn lost() {\n\tvar v = V { x: 1 }\n\tv.x = 2\n}\nvar xs: [int] = []\nfn add(i: int) {\n\tpush(xs, i)\n}\nfn main() {\n\tparallel for i in 0..10 {\n\t\tadd(i)\n\t}\n}'
err FDG0012 "a task runs on another thread" $'var n = 0\nfn work(i: int) -> int {\n\treturn n + i\n}\nfn main() {\n\tlet t = spawn work(1)\n\tprint(wait(t))\n}'
err FDG0012 "is changed, given to a function" $'let xs: [int] = [1, 2]\nfn bump() {\n\txs[0] = 3\n}\nfn main() {\n\tbump()\n\tlet out: [int] = array(2, 0)\n\tparallel for i in 0..2 {\n\t\tout[i] = xs[i]\n\t}\n}'
err FDG0012 "holds shared data" $'let rows: [[int]] = [[1], [2]]\nfn main() {\n\tlet out: [int] = array(2, 0)\n\tparallel for i in 0..2 {\n\t\tout[i] = rows[i][0]\n\t}\n}'
err FDG0012 "given to a function" $'let xs: [int] = [1, 2]\nfn first(a: [int]) -> int {\n\treturn a[0]\n}\nfn main() {\n\tlet out: [int] = array(2, 0)\n\tparallel for i in 0..2 {\n\t\tout[i] = first(xs)\n\t}\n}'
err FDG0006 "needs a type" $'var a = []\nfn main() {}'
err FDG0004 "already defined" $'fn hits() -> int {\n\treturn 1\n}\nvar hits = 2\nfn main() {}'
printf 'use world\nfn main() {\n\tprint(world._secret)\n}\n' > p.fdg
[ "$("$fledge" run p.fdg)" = 5 ] || fail "a global of another file whose name begins with _: $("$fledge" run p.fdg 2>&1)"
[ $bad = 0 ] && echo "globals: ok"
exit $bad
