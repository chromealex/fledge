#!/bin/bash
# Where an `invariant` is checked (spec/contracts.md) and where it is not: parameters of a struct of this file and of
# another one, other names of them, functions that only read or pass on, structs of one name in two files.
# Usage: tests/invariants.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
n=0
fail() { echo "FAIL $*"; bad=1; }

cat > geo.fdg <<'E'
const LEAST = 0

struct R {
	lo: int
	hi: int
	invariant lo <= hi && lo >= LEAST
}

struct Out {
	r: R
}

fn make() -> R {
	return R { lo: 1, hi: 2 }
}

fn late(n: int) -> int {
	if len(args()) > 50 {
		return 0
	}
	return n
}
E
printf 'struct R {\n\tlo: int\n\thi: int\n}\n' > plain.fdg
printf 'struct R {\n\tlo: int\n\tinvariant lo > 0\n}\n' > pos.fdg

# name, output of every mode (a part of it), program; `late` keeps FDG0024 out of it
case_() {
    n=$((n + 1))
    cat > "$1.fdg"
    local m out
    "$fledge" build "$1.fdg" -o fast > log && "$fledge" build --release --contracts=all "$1.fdg" -o all > log || { fail "$1 does not build: $(cat log)"; return; }
    for m in "$fledge run $1.fdg" "$fledge run --interpret $1.fdg" ./fast ./all; do
        out=$($m 2>&1 | tr '\n' ' ')
        case $out in *"$2"*) ;; *) fail "$1, $m: want $2, got $out" ;; esac
        case $out in *changed*) fail "$1 says changed: $out" ;; esac
    done
}
broken='"code":"FDG1028","message":"invariant lo <= hi && lo >= LEAST of R failed when f returned: r.lo = 9, r.hi = 2'
main='
fn main() {
	let r = geo.make()
	f(r)
	print("not found")
}'
case_ other_file "$broken" <<E
use geo

fn f(r: geo.R) {
	r.lo = geo.late(9)
}
$main
E
case_ other_file_name "$broken" <<E
use geo as g2

// hides the constant that the clause means
const LEAST = 100

fn f(r: g2.R) {
	let q = r
	q.lo = g2.late(9)
}
${main/geo/g2}
E
case_ other_file_generic "$broken" <<E
use geo

fn g[T](x: T, r: geo.R) -> T {
	r.lo = geo.late(0)
	return x
}

fn f(r: geo.R) -> int {
	if r.hi > 100 {
		return 0
	}
	let k = g(1, r)
	r.lo = geo.late(9)
	return k
}
$main
E
case_ other_file_good "3 3 " <<'E'
use geo

fn f(r: geo.R) {
	r.hi += 1
}

fn main() {
	let r = geo.make()
	f(r)
	print(r.hi)
	let r2 = r
	print(r2.hi)
}
E
# the same struct, not yet repaired, read or passed on in every way
case_ only_read "5 5 5 5 5 5 5 ok " <<'E'
use geo

interface Shown {
	fn show(s: Self, r: geo.R)
}

struct Screen {
	n: int
}

impl Shown for Screen {
	fn show(s: Screen, r: geo.R) {
		print(r.lo)
	}
}

fn number(n: int) {
	print(n)
}

fn part(r: geo.R) {
	number(r.lo)
}

fn whole(r: geo.R) {
	part(r)
}

fn value(g: fn(geo.R), r: geo.R) {
	g(r)
}

fn method(s: Shown, r: geo.R) {
	show(s, r)
}

fn kept(r: geo.R) {
	let all = [r]
	print(all[0].lo)
}

fn main() {
	let r = geo.make()
	r.lo = geo.late(5)
	part(r)
	whole(r)
	value(part, r)
	method(Screen { n: 1 }, r)
	kept(r)
	let f: fn(geo.R) = q => part(q)
	f(r)
	value(whole, r)
	r.hi = 10
	print("ok")
}
E
# structs of one name
case_ same_name "6 " <<'E'
use geo
use plain

fn f(r: plain.R) {
	r.lo = 9
}

fn main() {
	let a = geo.make()
	let b = plain.R { lo: 5, hi: len(args()) }
	f(b)
	b.lo = 5
	print(a.lo+b.lo)
}
E
case_ same_name_both '"message":"invariant lo > 0 of R failed: lo = 0"' <<'E'
use geo
use pos

fn main() {
	let a = geo.R { lo: geo.late(1), hi: 2 }
	let b = pos.R { lo: len(args()) }
	print(a.lo+b.lo)
}
E
# spec/contracts.md, "Not checked"
case_ not_checked "end " <<'E'
use geo

struct Own {
	lo: int
	invariant lo < 5
}

let one = Own { lo: 1 }

fn inside(o: geo.Out) {
	o.r.lo = geo.late(9)
}

fn items(rs: [Own]) {
	rs[0].lo = geo.late(9)
	for r in rs {
		r.lo = geo.late(9)
	}
}

fn global() {
	one.lo = geo.late(9)
}

fn main() {
	let r = Own { lo: 1 }
	r.lo = geo.late(9)
	inside(geo.Out { r: geo.make() })
	items([Own { lo: 1 }])
	global()
	print("end")
}
E
# certain: a compile error, in the file that calls
printf 'use geo\n\nfn f(r: geo.R) {\n\tr.lo = 9\n}\n\nfn main() {\n\tf(geo.make())\n}\n' > sure.fdg
out=$("$fledge" check sure.fdg)
case $out in *'"code":"FDG0024"'*'when f returned: r.lo = 9, r.hi = 2'*) ;; *) fail "certain: $out" ;; esac

[ $bad = 0 ] && echo "invariants: $n cases passed"
exit $bad
