#!/bin/bash
# Where an `invariant` is checked (spec/contracts.md) and where it is not: parameters of a struct of this file and of
# another one, other names of them, functions that only read or pass on, structs of one name in two files.
# Usage: tests/invariants.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")" && pwd)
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
broken='"code":"FDG1028","message":"invariant lo <= hi && lo >= LEAST of R failed: lo = 9, hi = 2","file":"geo.fdg","at":"6"'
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
# A later repair does not hide a failed check at the store.
case_ only_read '"code":"FDG1028","message":"invariant lo <= hi && lo >= LEAST of R failed: lo = 5, hi = 2","file":"geo.fdg","at":"6"' <<'E'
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
# The same reads and calls with a valid range. With contracts off the old program still runs too.
sed 's/r.lo = geo.late(5)/r.hi = 5; r.lo = geo.late(5)/' only_read.fdg | tr ';' '\n' > reads.fdg
case_ reads_valid "5 5 5 5 5 5 5 ok " < reads.fdg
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
# The first local store alone is enough. Separate cases below exercise the other paths.
case_ local_store '"code":"FDG1028","message":"invariant lo < 5 of Own failed: lo = 9","at":"5"' <<'E'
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
for mode in "" --interpret; do
    [ "$("$fledge" run $mode --no-contracts only_read.fdg | tr '\n' ' ')" = "5 5 5 5 5 5 5 ok " ] || fail "only_read $mode --no-contracts"
    [ "$("$fledge" run $mode --no-contracts local_store.fdg)" = end ] || fail "local_store $mode --no-contracts"
done
# Certain failure points at the store, before the function returns.
printf 'use geo\n\nfn f(r: geo.R) {\n\tr.lo = 9\n}\n\nfn main() {\n\tf(geo.make())\n}\n' > sure.fdg
out=$("$fledge" check sure.fdg)
case $out in *'"code":"FDG0024"'*'invariant lo <= hi && lo >= LEAST of R always fails here: lo = 9, hi = 2","at":"4:2-6"'*) ;; *) fail "certain: $out" ;; esac

cp "$here/invariant_stores.fdg" stores.fdg
"$fledge" build stores.fdg -o stores >/dev/null || fail "build stores"
"$fledge" build --release --contracts=all stores.fdg -o release >/dev/null || fail "build stores with checks"
"$fledge" build --release stores.fdg -o unchecked >/dev/null || fail "build stores without checks"
store() {
    local m out code want
    n=$((n + 1))
    want="{\"ok\":false,\"runtime_error\":{\"code\":\"FDG1028\",\"message\":\"invariant $2\",\"at\":\"$3\"}}"
    for m in run interpret tree fast release; do
        case $m in
            run) out=$("$fledge" run stores.fdg "$1" -8 2>&1) ;;
            interpret) out=$("$fledge" run --interpret stores.fdg "$1" -8 2>&1) ;;
            tree) out=$(FLEDGE_TREE=1 "$fledge" run --interpret stores.fdg "$1" -8 2>&1) ;;
            fast) out=$(./stores "$1" -8 2>&1) ;;
            release) out=$(./release "$1" -8 2>&1) ;;
        esac
        code=$?
        if [ "$1" = order ]; then
            [ "$code" = 0 ] && [ "$out" = $'3 1 2 1 4 1 3\nend' ] || fail "side effects $m: $out"
        elif [ "$1" = sort_trace ]; then
            [ "$code" = 0 ] && [ "$out" = $'3 3 1 1 8 1 3\nend' ] || fail "sort key effects $m: $out"
        elif [ "$#" = 1 ] && [ "$1" != alias_order ]; then
            [ "$code" = 0 ] && [ "$out" = end ] || fail "$1 $m: $out"
        elif [ "$1" = alias_order ]; then
            [ "$code" = 0 ] && [ "$out" = $'1 1\nend' ] || fail "alias side effects $m: $out"
        else
            [ "$code" = 101 ] && [ "$out" = "$want" ] || fail "$1 $m: exit $code, got $out, want $want"
        fi
    done
    if [ "$1" = sort_trace ]; then
        [ "$(./unchecked "$1" -8)" = $'3 3 1 1 8 1 3\nend' ] || fail "sort key effects unchecked"
    else
        [ "$(./unchecked "$1" -8 | tail -1)" = end ] || fail "$1 checked in default release"
    fi
}
for k in local global param field item map each indirect_inner; do store "$k" 'x>=0 of Inner failed: x = -8' 3; done
store alias 'x>=0 of Inner failed: x = -7' 3
store original 'x>=0 of Inner failed: x = -1' 3
store outer 'r.x<=5 of Box failed: r.x = 8' 8
store bag 'len(xs)<2 of Bag failed: len(xs) = 2' 13
store value 'x>=0 of Limit failed: x = -7' 18
store order
store alias_push 'len(xs)<2 of Bag failed: len(xs) = 2' 13
store alias_saved 'len(xs)<2 of Bag failed: len(xs) = 2' 13
store alias_pop 'len(xs)>0 of More failed: len(xs) = 0' 23
store alias_parent 'r.x<=5 of Box failed: r.x = 8' 8
store alias_loop 'xs[0].x<=5 of Row failed: len(xs) = 1' 28
store alias_order
for k in mutable_rebind mutable_snapshot owner_param_alias chain_alias; do store "$k" 'len(xs)<2 of Bag failed: len(xs) = 2' 13; done
for k in owner_param array_owner array_capture map_owner chain chain_recursive chain_reuse; do store "$k" 'r.x<=5 of Box failed: r.x = 8' 8; done
for k in array_rebind array_previous array_transferred map_insert_owner map_rebind map_previous; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
for k in indirect_named indirect_forward container_param container_forward container_map container_previous container_replace container_push grow_original grow_new grow_parent_changed container_parent_changed; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
for k in insert_new insert_old reverse_alias remove_moved remove_alias pop_alias pop_moved map_remove shuffle_helper sort_field sort_ties sort_named sort_saved; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
for k in compare_ties compare_reverse compare_forward; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
store compare_effects
store shuffle_valid
store sort_trace
store sort_empty
for k in rhs_replaced rhs_removed arg_replaced arg_removed arg_index; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
store arg_valid
store grow_once
store grow_detached
for k in choice_var choice_match choice_snapshot choice_result choice_return choice_loop choice_loop_copy choice_assign; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
for k in nested_removed nested_popped nested_moved nested_saved; do
    store "$k" 'r.x<=5 of Box failed: r.x = 8' 8
done
store nested_valid
store choice_loop_valid
store choice_once
store choice_fallback
store indirect_reassigned
store grow_valid
store container_valid
store array_replace_once
store map_detached
store escaped_valid
store array_owner_once
store map_replaced
store array_grown
store owner_param_item 'xs[0].x<=5 of Row failed: len(xs) = 1' 28
store indirect_valid
store chain_nested 'len(xs)>0 of More failed: len(xs) = 0' 23
store nested_pop 'len(xs)>0 of More failed: len(xs) = 0' 23
store nested_return 'len(xs)>0 of More failed: len(xs) = 0' 23
store owner_param_once
store mutable_fresh
store nested_short

[ $bad = 0 ] && echo "invariants: $n cases passed"
exit $bad
