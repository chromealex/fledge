#!/bin/bash
# Contracts (spec/contracts.md): a false requires, ensures or invariant stops with FDG1028 and the same message in
# every mode; a false requires names the line of the call; release builds keep only requires unless
# --contracts=all; --no-contracts leaves all out in every mode; json.read gives a broken invariant as its error;
# misuse is a compile error; `fledge fix` rewrites contracts of other languages; `fledge fmt` indents clauses.
# Usage: tests/contracts.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }

cat > p.fdg <<'FLEDGE'
struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}

fn isqrt(n: int) -> int requires n >= 0 {
	var r = 0
	while (r+1)*(r+1) <= n {
		r += 1
	}
	return r
}

fn bad_abs(x: int) -> int ensures result >= 0 {
	return x
}

fn grow(xs: [int])
	ensures len(xs) == old(len(xs)) + 2 {
	push(xs, 1)
}

fn find(xs: [str], s: str) -> int? ensures result < len(xs) {
	for i in 0..len(xs) {
		if xs[i] == s {
			return i + 1
		}
	}
	return none
}

fn parse(s: str) -> int! requires len(s) > 0 ensures result != 13 {
	return int(s)
}

fn shrink(r: Range) {
	r.lo = r.hi + 1
}

fn greet(name: str) -> str requires starts_with(name, "A") {
	return "hi " + name
}

fn hidden(n: int) -> int ensures result > n {
	let n = 100
	return n - 95
}

fn main() {
	let a = args()
	print("start")
	match a[0] {
		"requires" => print(isqrt(-4))
		"ensures" => print(bad_abs(-5))
		"old" => grow([1, 2])
		"optional" => print(find(["a", "b"], "b") ?? -1)
		"error" => print(parse("13") ?? -1)
		"str" => print(greet("bob"))
		"literal" => {
			let r = Range { lo: 5, hi: 1 }
			print(r.lo)
		}
		"changed" => shrink(Range { lo: 1, hi: 2 })
		"hidden" => print(hidden(10))
		"empty-array" => print(len(array(0, Range { lo: 5, hi: 1 })))
		_ => print("ok")
	}
}
FLEDGE

"$fledge" build p.fdg -o fast >/dev/null || fail "build"
"$fledge" build --release p.fdg -o rel >/dev/null || fail "build --release"
"$fledge" build --release --contracts=all p.fdg -o all >/dev/null || fail "build --release --contracts=all"
"$fledge" build --release --no-contracts p.fdg -o off >/dev/null || fail "build --release --no-contracts"
check() { # case, message, line, and for a requires the line of the clause
    local want="{\"ok\":false,\"runtime_error\":{\"code\":\"FDG1028\",\"message\":\"$2\",\"at\":\"$3\"${4:+,\"clause_line\":$4}}}"
    # a release build checks only requires; with --contracts=all it checks everything
    local rel=all
    case $2 in requires*) rel="rel all" ;; *) [ "$(./rel "$1" 2>&1 | head -1)" = start ] && ./rel "$1" >/dev/null 2>&1 || fail "$1 rel: checked $(./rel "$1" 2>&1)" ;; esac
    for mode in run interpret tree fast $rel; do
        case $mode in
            run) out=$("$fledge" run p.fdg "$1" 2>&1) ;;
            interpret) out=$("$fledge" run --interpret p.fdg "$1" 2>&1) ;;
            tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret p.fdg "$1" 2>&1) ;;
            fast) out=$(./fast "$1" 2>&1) ;;
            rel) out=$(./rel "$1" 2>&1) ;;
            all) out=$(./all "$1" 2>&1) ;;
        esac
        code=$?
        [ "$code" = 101 ] || fail "$1 $mode: exit code $code"
        printf '%s\n' "$out" | grep -qxF "$want" || fail "$1 $mode: got $out, want $want"
    done
}
check requires 'requires n >= 0 of isqrt failed: n = -4' 54 7
check ensures 'ensures result >= 0 of bad_abs failed: result = -5, x = -5' 15
check old 'ensures len(xs) == old(len(xs)) + 2 of grow failed: len(xs) = 3, old(len(xs)) = 2, old(len(xs)) + 2 = 4' 20
check optional 'ensures result < len(xs) of find failed: result = 2, len(xs) = 2, s = \"b\"' 24
check error 'ensures result != 13 of parse failed: result = 13, s = \"13\"' 33
check str 'requires starts_with(name, \"A\") of greet failed: name = \"bob\"' 59 41
check literal 'invariant lo <= hi of Range failed: lo = 5, hi = 1' 4
check empty-array 'invariant lo <= hi of Range failed: lo = 5, hi = 1' 4
check hidden 'ensures result > n of hidden failed: result = 5, n = 10' 45
check changed 'invariant lo <= hi of Range failed: lo = 3, hi = 2' 4

# --no-contracts: the same program runs on
[ "$(./off empty-array | tail -1)" = 0 ] || fail "--no-contracts empty array"
[ "$(./off requires | tail -1)" = 0 ] || fail "--no-contracts: $(./off requires)"
[ "$(./off ensures | tail -1)" = -5 ] || fail "--no-contracts ensures"
for m in "" --interpret; do
    [ "$("$fledge" run $m --no-contracts p.fdg requires | tail -1)" = 0 ] || fail "run $m --no-contracts"
    [ "$("$fledge" run $m --no-contracts p.fdg literal | tail -1)" = 5 ] || fail "run $m --no-contracts literal"
done

# a test that breaks a contract fails with FDG1028
cat > t.fdg <<'FLEDGE'
fn pos(x: int) -> int requires x > 0 {
	return x
}

test "fine" {
	assert pos(2) == 2
}

test "broken" {
	assert pos(-1) == -1
}
FLEDGE
for m in "" --interpret; do
    out=$("$fledge" test $m t.fdg)
    case $out in *'"passed":1'*'"failed":1'*FDG1028*'requires x > 0 of pos failed: x = -1'*) ;; *) fail "test $m: $out" ;; esac
    out=$("$fledge" test $m --no-contracts t.fdg)
    case $out in *'"passed":2'*'"failed":0'*) ;; *) fail "test $m --no-contracts: $out" ;; esac
done

# an invariant of a struct of another file holds where this file stores into it: through a parameter and an item
cat > shapes.fdg <<'FLEDGE'
struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}
FLEDGE
cat > other.fdg <<'FLEDGE'
use shapes

fn widen(r: shapes.Range) {
	r.lo -= 1
}

fn main() {
	let r = shapes.Range { lo: 1, hi: 3 }
	widen(r)
	print(r.lo)
	let rs = [r]
	rs[0].lo = 9
	print(rs[0].lo)
}
FLEDGE
"$fledge" build other.fdg -o other_fast >/dev/null || fail "build other.fdg"
"$fledge" build --release --contracts=all other.fdg -o other_all >/dev/null || fail "build --release --contracts=all other.fdg"
for mode in run interpret tree fast all; do
    case $mode in
        run) out=$("$fledge" run other.fdg 2>&1) ;;
        interpret) out=$("$fledge" run --interpret other.fdg 2>&1) ;;
        tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret other.fdg 2>&1) ;;
        *) out=$(./other_$mode 2>&1) ;;
    esac
    code=$?
    [ "$code" = 101 ] && [ "$(printf '%s\n' "$out" | head -1)" = 0 ] &&
        printf '%s\n' "$out" | grep -qF '"message":"invariant lo <= hi of Range failed: lo = 9, hi = 3","file":"shapes.fdg"' ||
        fail "invariant of another file, $mode: exit code $code, $out"
done

# misuse is a compile error
err() { # code, source
    printf '%s\n' "$2" > e.fdg
    out=$("$fledge" check e.fdg)
    case $out in *"\"$1\""*) ;; *) fail "check $1 for: $2: $out" ;; esac
}
err FDG0005 $'fn f(x: int) -> int requires result > 0 {\n\treturn x\n}\nfn main() {\n}'
err FDG0002 $'fn f(x: int) -> int requires old(x) > 0 {\n\treturn x\n}\nfn main() {\n}'
err FDG0005 $'fn f(x: int) ensures result > 0 {\n\tprint(x)\n}\nfn main() {\n}'
err FDG0004 $'fn f(result: int) -> int ensures result > 0 {\n\treturn result\n}\nfn main() {\n}'
err FDG0006 $'fn f(x: int) -> int requires x {\n\treturn x\n}\nfn main() {\n}'
err FDG0005 $'fn f(x: int) -> int requires y > 0 {\n\treturn x\n}\nfn main() {\n}'
err FDG0002 $'struct Box[T] {\n\tv: T\n\tinvariant true\n}\nfn main() {\n}'
err FDG0005 $'struct P {\n\tx: int\n\tinvariant z > 0\n}\nfn main() {\n}'

# contracts of other languages: fledge fix
fix() { # source, wanted after fix
    printf '%s\n' "$1" > f.fdg
    "$fledge" fix f.fdg >/dev/null
    got=$(cat f.fdg)
    [ "$got" = "$2" ] || fail "fix: $1
got:  $got
want: $2"
    "$fledge" check f.fdg >/dev/null || fail "fix result does not check: $got"
}
main=$'\nfn main() {\n}'
fix "fn f(x: int) -> int require x > 0 ensure Result > x {"$'\n\treturn x + 1\n}'"$main" \
    "fn f(x: int) -> int requires x > 0 ensures result > x {"$'\n\treturn x + 1\n}'"$main"
fix "fn f(x: int) -> int in (x > 0) out (r; r > x) {"$'\n\treturn x + 1\n}'"$main" \
    "fn f(x: int) -> int requires (x > 0) ensures (result > x) {"$'\n\treturn x + 1\n}'"$main"
fix "fn f(x: int) -> int pre(x > 0) post(r: r > x) {"$'\n\treturn x + 1\n}'"$main" \
    "fn f(x: int) -> int requires (x > 0) ensures (result > x) {"$'\n\treturn x + 1\n}'"$main"
fix "fn f(x: int) -> int with Pre => x > 0, Post => x < 9 {"$'\n\treturn x + 1\n}'"$main" \
    "fn f(x: int) -> int requires x > 0 ensures x < 9 {"$'\n\treturn x + 1\n}'"$main"
fix $'fn f(x: int) -> int {\n\trequire(x > 0)\n\tprecondition(x < 9, "small")\n\treturn x\n}'"$main" \
    $'fn f(x: int) -> int requires x > 0 requires x < 9 {\n\treturn x\n}'"$main"
fix $'fn f(x: int) -> int requires x > 0, "x must be positive" {\n\treturn x\n}'"$main" \
    $'fn f(x: int) -> int requires x > 0 {\n\treturn x\n}'"$main"
fix $'fn main() {\n\tlet x = 1\n\tassert x > 0, "x must be positive"\n}' \
    $'fn main() {\n\tlet x = 1\n\tassert x > 0 // x must be positive\n}'

# a struct of another file: its literals are checked too, and the error names that file. `len(args())` is 0, but
# not known when compiling, where a certain failure is FDG0024 (tests/static_contracts.sh)
mkdir mf
printf 'struct Range {\n\tlo: int\n\thi: int\n\tinvariant lo <= hi\n}\n\nfn make(a: int, b: int) -> Range requires a <= b {\n\treturn Range { lo: a, hi: b }\n}\n' > mf/shapes.fdg
printf 'use shapes\n\nfn main() {\n\tprint(shapes.make(1, 2).hi)\n\tlet r = shapes.Range { lo: 9 - len(args()), hi: 1 }\n\tprint(r.lo)\n}\n' > mf/main.fdg
want='{"ok":false,"runtime_error":{"code":"FDG1028","message":"invariant lo <= hi of Range failed: lo = 9, hi = 1","file":"mf/shapes.fdg","at":"4"}}'
for m in "" --interpret; do
    out=$("$fledge" run $m mf/main.fdg 2>&1)
    [ "$out" = "2"$'\n'"$want" ] || fail "two files $m: $out"
done
# a false requires in another file: the line of the call in this one, the clause in that one
printf 'use shapes\n\nfn main() {\n\tprint(shapes.make(3 - len(args()), 2).hi)\n}\n' > mf/main.fdg
want='{"ok":false,"runtime_error":{"code":"FDG1028","message":"requires a <= b of make failed: a = 3, b = 2","at":"4","clause_file":"mf/shapes.fdg","clause_line":7}}'
"$fledge" build --release mf/main.fdg -o mrel >/dev/null || fail "build two files"
for m in run interpret tree rel; do
    case $m in
        run) out=$("$fledge" run mf/main.fdg 2>&1) ;;
        interpret) out=$("$fledge" run --interpret mf/main.fdg 2>&1) ;;
        tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret mf/main.fdg 2>&1) ;;
        rel) out=$(./mrel 2>&1) ;;
    esac
    [ "$out" = "$want" ] || fail "two files requires $m: $out"
done

# json.read and config.read: data that breaks an invariant is their error, not a stop
cat > j.fdg <<'FLEDGE'
use json

struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}

fn main() {
	if let r = json.read(Range, "{\"lo\": 9, \"hi\": 5}") {
		print(r.lo)
	} else e {
		print(e)
	}
	print((json.read(Range, "{\"lo\": 1, \"hi\": 5}") ?? Range { lo: 0, hi: 0 }).hi)
}
FLEDGE
want='json: invariant lo <= hi of Range failed: lo = 9, hi = 5 at line 1, column 19
5'
"$fledge" build j.fdg -o jfast >/dev/null || fail "build j"
"$fledge" build --release --contracts=all j.fdg -o jall >/dev/null || fail "build j all"
for m in run interpret tree fast all; do
    case $m in
        run) out=$("$fledge" run j.fdg 2>&1) ;;
        interpret) out=$("$fledge" run --interpret j.fdg 2>&1) ;;
        tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret j.fdg 2>&1) ;;
        fast) out=$(./jfast 2>&1) ;;
        all) out=$(./jall 2>&1) ;;
    esac
    [ "$out" = "$want" ] || fail "json.read $m: $out"
done

# Two contract words can also mean a condition calling a function.
cat > words.fdg <<'FLEDGE'
fn ensures(x: bool) -> bool { return x }
fn a(x: bool) -> int!requires ensures (x) { return 1 }
fn b(x: bool) -> int! requires ensures(x) { return 2 }
fn c(x: bool) -> int! requires
	ensures(x) { return 3 }
FLEDGE
"$fledge" check words.fdg >/dev/null || fail "contract with a call"
"$fledge" fmt words.fdg >/dev/null || fail "fmt contract with a call"
"$fledge" check words.fdg >/dev/null || fail "contract with a call after fmt"

# fmt indents clauses on lines of their own
printf 'fn f(n: int) -> int\nrequires n > 0\n    ensures result > n {\nreturn n + 1\n}\n' > m.fdg
"$fledge" fmt m.fdg >/dev/null
[ "$(cat m.fdg)" = $'fn f(n: int) -> int\n\trequires n>0\n\tensures result>n {\n\treturn n+1\n}' ] || fail "fmt: $(cat m.fdg)"

# structs of other files (stage 06): through `use x as y`, a folder, a third file that changes it, a struct of a
# third file inside one with its own invariant, a helper and a constant of the struct's file in the clause, two files
# with a struct of the same name, globals of both files, an impl in this file, value structs and a generic struct.
# The argument is the case, so n is 1. A warning anywhere (here FDG2004 in lost.fdg) must not leave the checks out (before 23 Dec it did, in every mode).
mkdir -p xf/geo
printf 'struct Range {\n\tlo: int\n\thi: int\n\tinvariant lo <= hi\n}\n\nvar cur = Range { lo: 1, hi: 2 }\n' > xf/shapes.fdg
cp xf/shapes.fdg xf/geo/shapes.fdg
printf 'struct Range {\n\tlo: int\n\thi: int\n\tinvariant lo >= 0\n}\n' > xf/other.fdg
printf 'const MAX = 10\n\nfn small(x: int) -> bool {\n\treturn x <= MAX\n}\n\nstruct Lim {\n\thi: int\n\tinvariant small(hi)\n}\n\nvalue struct P {\n\tx: int\n\tinvariant x >= 0\n}\n' > xf/lim.fdg
printf 'use shapes\n\nstruct Box {\n\tr: shapes.Range\n\tinvariant r.hi < 100\n}\n\nfn widen(r: shapes.Range, n: int) {\n\tr.lo = n\n}\n' > xf/box.fdg
printf 'value struct V {\n\tx: int\n}\n\nfn lost() {\n\tvar v = V { x: 1 }\n\tv.x = 2\n}\n' > xf/lost.fdg
cat > xf/main.fdg <<'FLEDGE'
use shapes as s
use geo/shapes as g
use other
use box
use lim
use lost

struct Range {
	lo: int
	hi: int
}

struct Pair[A, B] {
	a: A
	b: B
}

interface Bump {
	fn bump(x: Self, n: int)
}

impl Bump for s.Range {
	fn bump(r: s.Range, n: int) {
		r.lo += n
	}
}

var mine = s.Range { lo: 1, hi: 3 }

fn set_mine(n: int) {
	mine.lo = n
}

fn main() {
	let n = len(args())
	let c = n == 0 ? 0 : int(args()[0])
	let own = Range { lo: 9, hi: 1 }
	own.lo = 10 + n
	let r = s.Range { lo: 1, hi: 3 }
	let q = other.Range { lo: 5, hi: 1 }
	let b = box.Box { r: s.Range { lo: 1, hi: 3 } }
	let t = lim.Lim { hi: 1 }
	var p = lim.P { x: 1 }
	let pair = Pair { a: s.Range { lo: 1, hi: 3 }, b: 0 }
	print("ready")
	if c == 1 { r.lo = 9 + n }
	if c == 2 { let x = g.Range { lo: 9 + n, hi: 3 } }
	if c == 3 { box.widen(r, 9 + n) }
	if c == 4 { b.r.lo = 9 + n }
	if c == 5 { b.r.hi = 500 + n }
	if c == 6 { t.hi = 50 + n }
	if c == 7 { q.lo = n - 2 }
	if c == 8 { s.cur.lo = 9 + n }
	if c == 9 { set_mine(9 + n) }
	if c == 10 { bump(r, 100 + n) }
	if c == 11 { p.x = n - 2 }
	if c == 12 { pair.a.lo = 9 + n }
}
FLEDGE
want=(- 'lo <= hi of Range failed: lo = 10, hi = 3' 'lo <= hi of Range failed: lo = 10, hi = 3' 'lo <= hi of Range failed: lo = 10, hi = 3'
    'lo <= hi of Range failed: lo = 10, hi = 3' 'r.hi < 100 of Box failed: r.hi = 501' 'small(hi) of Lim failed: hi = 51'
    'lo >= 0 of Range failed: lo = -1' 'lo <= hi of Range failed: lo = 10, hi = 2' 'lo <= hi of Range failed: lo = 10, hi = 3'
    'lo <= hi of Range failed: lo = 102, hi = 3' 'x >= 0 of P failed: x = -1' 'lo <= hi of Range failed: lo = 10, hi = 3')
"$fledge" check xf/main.fdg | grep -q FDG2004 || fail "other files: no FDG2004 to test with"
"$fledge" build --release --contracts=all xf/main.fdg -o xf_all >/dev/null || fail "build --release --contracts=all xf/main.fdg"
for mode in run interpret tree all; do
    for c in 1 2 3 4 5 6 7 8 9 10 11 12; do
        case $mode in
            run) out=$("$fledge" run xf/main.fdg $c 2>&1) ;;
            interpret) out=$("$fledge" run --interpret xf/main.fdg $c 2>&1) ;;
            tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret xf/main.fdg $c 2>&1) ;;
            all) out=$(./xf_all $c 2>&1) ;;
        esac
        printf '%s\n' "$out" | grep -qx ready && printf '%s\n' "$out" | grep -qF "\"FDG1028\",\"message\":\"invariant ${want[$c]}\"" ||
            fail "other files, case $c, $mode: $out"
    done
done

[ $bad = 0 ] && echo "contracts: all passed"
exit $bad
