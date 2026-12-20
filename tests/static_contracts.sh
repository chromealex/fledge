#!/bin/bash
# Contracts that certainly fail are a compile error, FDG0024 (src/refute.rs, spec/contracts.md): the place of the
# call, the clause and the values. What may not happen, or is not certain, is never reported: such programs compile
# and behave as before. `fledge test` and `--no-contracts` report nothing.
# Usage: tests/static_contracts.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
n=0
fail() { echo "FAIL $*"; bad=1; }

cat > head.fdg <<'FLEDGE'
fn root(n: int) -> int requires n >= 0 {
	return n
}

fn first(xs: [int]) -> int requires len(xs) > 0 {
	return xs[0]
}

fn half(x: f64) -> f64 requires x > 0.0 {
	return x/2.0
}

fn greet(name: str) -> str requires starts_with(name, "A") {
	return "hi " + name
}

fn neg(x: int) -> int ensures result >= 0 {
	return x
}

struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}

fn width(r: Range) -> int requires r.hi-r.lo < 100 {
	return r.hi - r.lo
}

fn shrink(r: Range) {
	r.lo = r.hi+1
}

enum Shape {
	Dot
	Line(int)
}

fn size(s: Shape) -> int {
	match s {
		Shape.Dot => return 0
		Shape.Line(n) => return root(n)
	}
}

fn grow(xs: [int], x: int) {
	push(xs, x)
}

fn drop(xs: [int]) {
	pop(xs)
}

fn maybe() -> bool {
	return len(args()) > 5
}

fn same[T](x: T, n: int) -> T requires n == 1 {
	return x
}

FLEDGE
lines=$(wc -l < head.fdg)
# body of main, the line in it, message
refuted() {
    n=$((n + 1))
    { cat head.fdg; printf 'fn main() {\n%s\n}\n' "$1"; } > r.fdg
    local out at
    out=$("$fledge" check r.fdg)
    at=${4:-$((lines + 1 + $2))}
    case $out in *"\"code\":\"FDG0024\",\"message\":\"$3\",\"at\":\"$at:"*) ;; *) fail "no FDG0024 at $at for: $1: $out" ;; esac
    # it is true: the program stops with FDG1028 when it is not compiled first
    out=$("$fledge" run --no-contracts r.fdg 2>&1)
    case $out in *FDG0024*) fail "--no-contracts reports $1" ;; esac
    { cat head.fdg; printf 'fn body() {\n%s\n}\n\ntest "t" {\n\tbody()\n}\n' "$1"; } > t.fdg
    out=$("$fledge" test t.fdg 2>/dev/null)
    case $out in *FDG1028*) ;; *) fail "refuted, but holds when it runs: $1: $out" ;; esac
}
# body of main, output of run
silent() {
    n=$((n + 1))
    { cat head.fdg; printf 'fn main() {\n%s\n}\n' "$1"; } > s.fdg
    local out m
    out=$("$fledge" check s.fdg)
    case $out in '{"ok":true'*) ;; *) fail "check of: $1: $out" ; return ;; esac
    for m in "" --interpret; do
        out=$("$fledge" run $m s.fdg 2>/dev/null)
        case $out in "$2"*) ;; *) fail "run $m of: $1: got $out" ;; esac
    done
}
t=$'\t'

# constants, ranges, arithmetic
refuted "${t}print(root(-4))" 1 'requires n >= 0 of root always fails here: n = -4'
refuted "${t}let a = 3${NL:-
}${t}let b = a-7
${t}print(root(b*2))" 3 'requires n >= 0 of root always fails here: n = -8'
refuted "${t}let k = -1-len(args())
${t}print(root(k))" 2 'requires n >= 0 of root always fails here: n = (at most -1)'
refuted "${t}print(half(0.5-1.0))" 1 'requires x > 0.0 of half always fails here: x = -0.5'
refuted "${t}print(greet(\"bob\"))" 1 'requires starts_with(name, \"A\") of greet always fails here: name = \"bob\"'
refuted "${t}print(neg(-5))" 1 'ensures result >= 0 of neg always fails here: result = -5, x = -5'
refuted "${t}print(same(\"a\", 2))" 1 'requires n == 1 of same always fails here: n = 2'
# arrays and structs, also through another name and a call
refuted "${t}let xs: [int] = []
${t}print(first(xs))" 2 'requires len(xs) > 0 of first always fails here: len(xs) = 0'
refuted "${t}let xs = [1]
${t}let ys = xs
${t}drop(ys)
${t}print(first(xs))" 4 'requires len(xs) > 0 of first always fails here: len(xs) = 0'
refuted "${t}let r = Range { lo: 5, hi: 1 }
${t}print(r.lo)" 1 'invariant lo <= hi of Range always fails here: lo = 5, hi = 1'
refuted "${t}print(width(Range { lo: 1, hi: 200 }))" 1 'requires r.hi-r.lo < 100 of width always fails here: r.hi-r.lo = 199'
refuted "${t}shrink(Range { lo: 1, hi: 2 })" 1 'invariant lo <= hi of Range always fails here: lo = 3, hi = 2' "$(grep -n 'r.lo = r.hi+1' head.fdg | cut -d: -f1)"
# branches that are certainly taken, and what comes after those that may be
refuted "${t}let n = 4
${t}if n > 3 {
${t}${t}print(root(-n))
${t}}" 3 'requires n >= 0 of root always fails here: n = -4'
refuted "${t}if maybe() {
${t}${t}print(1)
${t}}
${t}print(root(-1))" 4 'requires n >= 0 of root always fails here: n = -1'
refuted "${t}for i in 0..3 {
${t}${t}print(root(1-i))
${t}}" 2 'requires n >= 0 of root always fails here: n = -1'
refuted "${t}var i = 3
${t}while i > 0 {
${t}${t}i -= 2
${t}}
${t}print(root(i))" 5 'requires n >= 0 of root always fails here: n = -1'
refuted "${t}for i in 0..1000000 {
${t}${t}print(root(-1-i))
${t}}" 2 'requires n >= 0 of root always fails here: n = -1'

# not certain: the values
silent "${t}print(root(len(args())-1 + 1))" 0
silent "${t}let xs: [int] = []
${t}if !maybe() {
${t}${t}push(xs, 7)
${t}}
${t}print(first(xs))" 7
silent "${t}var n = -1
${t}if !maybe() {
${t}${t}n = 5
${t}}
${t}print(root(n))" 5
silent "${t}var n = -1
${t}for i in 0..len(args())+3 {
${t}${t}n = i
${t}}
${t}print(root(n))" 2
silent "${t}let xs: [int] = []
${t}for i in 0..100 {
${t}${t}grow(xs, i)
${t}}
${t}print(first(xs))" 0
silent "${t}let box = [[0]]
${t}let xs = box[0]
${t}drop(xs)
${t}let ys = box[0]
${t}push(ys, 3)
${t}print(first(xs))" 3
silent "${t}let r = Range { lo: 1, hi: 900 }
${t}let box = [r]
${t}box[0].lo = 890
${t}print(width(r))" 10
silent "${t}let r = Range { lo: 1, hi: 900 }
${t}let set: fn(int) -> int = x => bump(r, x)
${t}print(set(895))
${t}print(width(r))
}

fn bump(r: Range, x: int) -> int {
${t}r.lo = x
${t}return x" 895
silent "${t}var big = 9223372036854775807
${t}big += 1
${t}print(wide(big))
}

fn wide(n: long) -> int requires n < 0 {
${t}return 1" 1
# not certain: that the call is reached
silent "${t}if maybe() {
${t}${t}print(root(-1))
${t}}
${t}print(1)" 1
silent "${t}print(1)
${t}if !maybe() {
${t}${t}return
${t}}
${t}print(root(-1))" 1
silent "${t}print(1)
${t}if !maybe() {
${t}${t}exit(0)
${t}}
${t}print(root(-1))" 1
silent "${t}print(1)
${t}leave()
${t}print(root(-1))
}

fn leave() {
${t}if !maybe() {
${t}${t}exit(0)
${t}}" 1
silent "${t}var i = 0
${t}while true {
${t}${t}i += 1
${t}${t}if i+len(args()) > 99 {
${t}${t}${t}print(i)
${t}${t}${t}exit(0)
${t}${t}}
${t}}
${t}print(root(-1))" 100
silent "${t}let no = false
${t}if no && root(-1) > 0 {
${t}${t}print(2)
${t}}
${t}print(size(Shape.Dot))" 0
silent "${t}for i in 0..len(args()) {
${t}${t}print(root(-1))
${t}}
${t}print(1)" 1
silent "${t}let f: fn(int) -> int = x => root(x-5)
${t}print(1)" 1
silent "${t}for i in 0..9 {
${t}${t}if i+len(args()) >= 1 {
${t}${t}${t}break
${t}${t}}
${t}${t}print(i)
${t}}" 0
silent "${t}print(1)
}

fn never() {
${t}print(root(-1))" 1
# a value in an enum: the call inside the function that main calls
{ cat head.fdg; printf 'fn main() {\n\tprint(size(Shape.Line(-2)))\n}\n'; } > r.fdg
at=$(grep -n 'return root(n)' r.fdg | cut -d: -f1)
out=$("$fledge" check r.fdg)
case $out in *'"code":"FDG0024","message":"requires n >= 0 of root always fails here: n = -2","at":"'"$at:"*) ;; *) fail "enum: $out" ;; esac

# run and build refuse it too; a release build keeps only requires, so it does not report an ensures
printf 'fn neg(x: int) -> int ensures result >= 0 {\n\treturn x\n}\n\nfn main() {\n\tprint(neg(-5))\n}\n' > e.fdg
for cmd in "run" "run --interpret" "build -o e" "build --release --contracts=all -o e"; do
    case $("$fledge" $cmd e.fdg 2>&1) in *FDG0024*) ;; *) fail "$cmd does not report" ;; esac
done
"$fledge" build --release e.fdg -o e >/dev/null || fail "build --release of a false ensures"
[ "$(./e)" = -5 ] || fail "release: $(./e)"
# a copy of a value struct changes alone
printf 'value struct V {\n\tn: int\n}\n\nfn root(n: int) -> int requires n >= 0 {\n\treturn n\n}\n\nfn main() {\n\tvar a = V { n: 4 }\n\tvar b = a\n\tb.n = -1\n\tprint(root(a.n)+b.n)\n\tb = a\n\ta.n = -1\n\tprint(root(b.n)+a.n)\n}\n' > v.fdg
[ "$("$fledge" run v.fdg 2>&1)" = "$(printf '3\n3')" ] || fail "value struct: $("$fledge" run v.fdg 2>&1)"
# a file without main: nothing is certain
printf 'fn root(n: int) -> int requires n >= 0 {\n\treturn n\n}\n\nfn f() -> int {\n\treturn root(-1)\n}\n' > l.fdg
case $("$fledge" check l.fdg) in '{"ok":true'*) ;; *) fail "file without main" ;; esac

[ $bad = 0 ] && echo "static contracts: $n cases passed"
exit $bad
