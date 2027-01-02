#!/bin/bash
# `value struct` (spec/values.md): errors, the lost-change warning, fixes, outline, and plain `struct` unchanged.
# Usage: tests/value_structs.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
prog() {
	printf 'value struct V {\n\tx: f64\n\ty: f64\n}\nvalue struct T {\n\tpos: V\n\tid: int\n}\nstruct S {\n\tt: T\n}\nfn f(t: T, ts: [T], s: S) -> int {\n\t%s\n\treturn 0\n}\nfn main() {\n}\n' "$1"
}
# ok STATEMENTS: no error, no warning
ok() {
	prog "$1" > a.fdg
	"$fledge" check a.fdg > out 2>&1 || { echo "FAIL rejected: $1"; cat out; bad=1; return; }
	grep -q FDG2004 out && { echo "FAIL warns: $1"; cat out; bad=1; }
}
# wrong STATEMENTS CODE TEXT: an error with this code and text
wrong() {
	prog "$1" > a.fdg
	"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted: $1"; bad=1; return; }
	grep -q "\"code\":\"$2\"" out && grep -qF -- "$3" out || { echo "FAIL $1"; cat out; bad=1; }
}
# warns STATEMENTS: accepted, with warning FDG2004
warns() {
	prog "$1" > a.fdg
	"$fledge" check a.fdg > out 2>&1 || { echo "FAIL rejected: $1"; cat out; bad=1; return; }
	grep -q FDG2004 out || { echo "FAIL no warning: $1"; cat out; bad=1; }
}
ok 'ts[0].pos.x += 1.0'
ok 'ts[0] = t'
ok 's.t.id = 2'
ok 'var u = t
	u.id = 3
	ts[0] = u'
ok 'var u = ts[0]
	u.pos.x = 1.0
	print(u.pos.x)'
ok 'for i in 0..len(ts) {
		var u = ts[i]
		u.id += 1
		ts[i] = u
	}'
ok 'var u = t
	for i in 0..3 {
		print(u.id)
		u.id += 1
	}'
wrong 't.id = 1' FDG0007 '`t` is a parameter, loop or pattern variable'
wrong 't.pos.x = 1.0' FDG0007 'is a value struct'
wrong 'let u = t
	u.id = 1
	print(u.id)' FDG0007 'declare it with `var`'
wrong 'for u in ts {
		u.id = 1
	}' FDG0007 'Change the original'
warns 'var u = ts[0]
	u.id = 5'
warns 'var u = t
	ts[0] = u
	u.id = 7'
warns 'for i in 0..len(ts) {
		var u = ts[i]
		u.pos.y -= 1.0
	}'
# parallel code changes only item i of an array of value structs
ok 'parallel for i in 0..len(ts) {
		ts[i].pos.x += f64(len(ts))
	}'
wrong 'parallel for i in 0..len(ts) - 1 {
		ts[i].pos.x = ts[i + 1].pos.x
	}' FDG0011 'only use item i'
wrong 'let us = ts
	parallel for i in 0..len(ts) {
		ts[i].id = 1
		print(us[0].id)
	}' FDG0011 'only use item i'
wrong 'parallel for t in ts {
		t.id = 1
	}' FDG0007 'Change the original'
# a field that a value struct cannot hold
printf 'value struct N {\n\tname: str\n}\nfn main() {\n}\n' > a.fdg
"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted str field"; bad=1; }
grep -q '"code":"FDG0022"' out || { echo "FAIL no FDG0022"; cat out; bad=1; }
printf 'struct P {\n\tx: int\n}\nvalue struct N {\n\tp: P\n}\nfn main() {\n}\n' > a.fdg
"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted plain struct field"; bad=1; }
grep -q '"code":"FDG0022"' out || { echo "FAIL no FDG0022 for a plain struct"; cat out; bad=1; }
printf 'value struct Pair[A] {\n\ta: A\n}\nfn main() {\n\tlet p = Pair[str] { a: "x" }\n\tprint(p.a)\n}\n' > a.fdg
"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted generic value struct of str"; bad=1; }
grep -q '"code":"FDG0022"' out || { echo "FAIL no FDG0022 for Pair[str]"; cat out; bad=1; }
# a value struct in itself has no end, directly, through another one, or through a generic one
for t in 'value struct V {\n\ta: int\n\tv: V\n}' 'value struct V {\n\ta: W\n}\nvalue struct W {\n\tb: V\n}' 'value struct V {\n\ta: G[int]\n}\nvalue struct G[T] {\n\tv: V\n\tt: T\n}'; do
	printf "$t"'\nfn main() {\n\tlet l: [V] = []\n\tprint(len(l))\n}\n' > a.fdg
	"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted a value struct in itself"; cat a.fdg; bad=1; }
	grep -q '"code":"FDG0022".*so it has no end' out || { echo "FAIL no FDG0022 for a value struct in itself"; cat out; bad=1; }
done
# the fix of a `let` is `var`
printf 'value struct P {\n\tx: int\n}\nfn main() {\n\tlet p = P { x: 1 }\n\tp.x = 2\n\tprint(p.x)\n}\n' > a.fdg
"$fledge" fix a.fdg > out 2>&1 || { echo "FAIL fix"; cat out; bad=1; }
grep -q 'var p = P' a.fdg || { echo "FAIL let not made var"; cat a.fdg; bad=1; }
[ "$("$fledge" run a.fdg)" = 2 ] || { echo "FAIL fixed program"; bad=1; }
# a plain struct keeps its meaning: shared
printf 'struct P {\n\tx: int\n}\nfn set(p: P) {\n\tp.x = 5\n}\nfn main() {\n\tlet a = P { x: 1 }\n\tlet b = a\n\tset(b)\n\tprint(a.x)\n}\n' > a.fdg
for m in "run" "run --interpret"; do
	[ "$("$fledge" $m a.fdg)" = 5 ] || { echo "FAIL plain struct not shared ($m)"; bad=1; }
done
# `value` is still a name
printf 'struct P {\n\tvalue: int\n}\nfn value(p: P) -> int {\n\treturn p.value\n}\nfn main() {\n\tprint(value(P { value: 4 }))\n}\n' > a.fdg
[ "$("$fledge" run a.fdg)" = 4 ] || { echo "FAIL value as a name"; "$fledge" run a.fdg; bad=1; }
# outline and fmt keep `value`
printf 'value struct P {\n\tx: int\n}\nfn main() {\n}\n' > a.fdg
"$fledge" outline a.fdg | grep -q '^value struct P' || { echo "FAIL outline"; "$fledge" outline a.fdg; bad=1; }
"$fledge" fmt a.fdg >/dev/null 2>&1
grep -q '^value struct P {' a.fdg || { echo "FAIL fmt"; cat a.fdg; bad=1; }
# a vector that no variable, item or field holds, also as a part of a value struct
for x in 'mk().x = 3.0' 'mk().xy = vec2(1.0)' 'mk()[0] += 1.0' 'mm()[0] = mk()' 'mb().v.x = 1.0' 'id(v).x = 1.0' 'freeze(v).x = 1.0' '(b.k>0 ? v : mk()).x = 1.0'; do
	printf 'value struct B { v: vec3, k: int }\nfn mk() -> vec3 = vec3(1.0, 2.0, 3.0)\nfn mm() -> mat3 = mat3(1.0)\nfn mb() -> B = B { v: mk(), k: 1 }\nfn id[T](v: T) -> T = v\nfn main() {\n\tvar b = mb()\n\tvar v = mk()\n\tb.v.x = v.y\n\tv.x = 1.0\n\t[v][0].x = 1.0\n\tprint(b.v.x+v.x)\n\t%s\n}\n' "$x" > a.fdg
	"$fledge" check a.fdg > out 2>&1 && { echo "FAIL accepted: $x"; bad=1; }
	[ "$(grep -o '"code"' out | wc -l)" -eq 1 ] && grep -q '"code":"FDG0007".*not stored anywhere.*"at":"13:' out || { echo "FAIL $x"; cat out; bad=1; }
done
[ $bad = 0 ] && echo "value structs ok"
exit $bad
