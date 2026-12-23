#!/bin/bash
# Proof of contracts (spec/verify.md): @verify functions whose contracts hold build, also over arrays, with
# forall, exists and decreases of recursion, with T?, T!, enums with values, value structs, maps and globals; a
# clause that may fail is FDG0033 with values; arrays and maps that may be one are not told apart; what this
# version cannot prove is FDG0034; without z3 the warning FDG2112, and the program still runs; loop clauses parse
# and do not change programs without @verify.
# Usage: tests/verify.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
# the proofs need z3; without it only what does not prove anything is tested
z3=0; command -v "${FLEDGE_Z3:-z3}" >/dev/null && z3=1

cat > ok.fdg <<'FLEDGE'
@verify
fn isqrt(n: int) -> int
	requires n >= 0 && n <= 1_000_000
	ensures result*result <= n && (result+1)*(result+1) > n {
	var r = 0
	while (r+1)*(r+1) <= n
		invariant r >= 0 && r*r <= n
		decreases n - r*r {
		r += 1
	}
	return r
}

@verify
fn sum_to(n: int) -> long
	requires n >= 0 && n <= 100_000
	ensures result == n * (n - 1) / 2 {
	var s: long = 0
	for i in 0..n
		invariant s == i * (i - 1) / 2 {
		s += i
	}
	return s
}

@verify
fn half(x: int) -> int requires x >= 0 ensures result * 2 <= x {
	return x / 2
}

@verify
fn first_third(n: int) -> int requires n >= 1 && n < 1000 ensures result <= n {
	var i = 1
	while true
		invariant i >= 1 && i <= n {
		if i * 3 >= n { break }
		i += 1
	}
	assert i >= 1
	return half(i) + 1
}

fn main() {
	print(isqrt(17))
	print(sum_to(10))
	print(first_third(30))
}
FLEDGE
out=$("$fledge" check ok.fdg 2>&1) || fail "proved program: $out"
[ $z3 = 0 ] || ! echo "$out" | grep -q FDG || fail "proved program: $out"
out=$("$fledge" run ok.fdg 2>/dev/null)
[ "$out" = "$(printf '4\n45\n6')" ] || fail "run: $out"

cat > bad.fdg <<'FLEDGE'
@verify
fn add(a: int, b: int) -> int ensures result >= a {
	return a + b
}

@verify
fn caller(y: int) -> int requires y > -10 && y < 10 {
	return half(y)
}

fn half(x: int) -> int requires x >= 0 {
	return x / 2
}

@verify
fn count(n: int) -> int requires n >= 0 && n < 100 ensures result == n {
	var i = 0
	while i < n
		invariant i <= n
		invariant i >= 1 {
		i += 1
	}
	return i
}

@verify
fn spin(n: int) {
	var i = n
	while i > 0
		decreases i {
		i += 1
	}
}

fn main() {
	print(add(1, 2) + caller(3) + count(4))
	spin(0)
}
FLEDGE
out=$("$fledge" check bad.fdg 2>&1)
[ $z3 = 1 ] && {
echo "$out" | grep -q '"code":"FDG0033","message":"ensures result >= a of add may fail at the return on line 3: not proved, for example with a = [-0-9]*, b = -' \
    || fail "ensures with a counterexample: $out"
echo "$out" | grep -q '`a + b` may leave the int range' || fail "int overflow: $out"
echo "$out" | grep -q 'requires x >= 0 of half may fail here: not proved, for example with y = -' || fail "requires of a call: $out"
echo "$out" | grep -q 'invariant i >= 1 may be false when the loop starts' || fail "invariant at the start: $out"
echo "$out" | grep -q 'ensures result == n of count' && fail "an invariant that fails at the start still helps after the loop: $out"
echo "$out" | grep -q 'decreases i may not go down in a round' || fail "decreases: $out"
}
FLEDGE_VERIFY=off "$fledge" check bad.fdg >/dev/null 2>&1 || fail "FLEDGE_VERIFY=off still proves"

cat > arrays.fdg <<'FLEDGE'
@verify
fn sum(xs: [int]) -> long
	requires forall i in 0..len(xs): xs[i] >= 0
	ensures result >= 0 {
	var s: long = 0
	for i in 0..len(xs)
		invariant s >= 0 && s <= i * 2147483647 {
		s += xs[i]
	}
	return s
}

@verify
fn max_of(xs: [int]) -> int
	requires len(xs) > 0
	ensures forall i in 0..len(xs): xs[i] <= result
	ensures exists i in 0..len(xs): xs[i] == result {
	var m = xs[0]
	var at = 0
	for i in 1..len(xs)
		invariant 0 <= at && at < len(xs) && xs[at] == m
		invariant forall j in 0..i: xs[j] <= m {
		if xs[i] > m {
			m = xs[i]
			at = i
		}
	}
	return m
}

@verify
fn search(xs: [int], x: int) -> int
	requires forall i in 0..len(xs) - 1: xs[i] <= xs[i + 1]
	ensures result == -1 || (0 <= result && result < len(xs) && xs[result] == x) {
	var lo = 0
	var hi = len(xs)
	while lo < hi
		invariant 0 <= lo && lo <= hi && hi <= len(xs)
		decreases hi - lo {
		let mid = lo + (hi - lo) / 2
		if xs[mid] == x { return mid }
		if xs[mid] < x { lo = mid + 1 } else { hi = mid }
	}
	return -1
}

@verify
fn fill(xs: [int], v: int)
	ensures forall i in 0..len(xs): xs[i] == v
	ensures len(xs) == old(len(xs)) {
	for i in 0..len(xs)
		invariant forall j in 0..i: xs[j] == v {
		xs[i] = v
	}
}

@verify
fn add(xs: [int], x: int)
	requires len(xs) < 1000
	ensures len(xs) == old(len(xs)) + 1 {
	push(xs, x)
}

@verify
fn fact(n: int) -> long requires n >= 0 && n <= 20 decreases n {
	if n == 0 { return 1 }
	return 1
}

@verify
fn count_down(n: int) -> int requires n >= 0 && n < 100 ensures result == 0 decreases n {
	if n == 0 { return 0 }
	return count_down(n - 1)
}

@verify
fn bad_index(xs: [int], i: int) -> int {
	return xs[i]
}

@verify
fn bad_rec(n: int) -> int requires n >= 0 && n < 100 decreases n {
	if n == 0 { return 0 }
	return bad_rec(n)
}

@verify
fn uses_fill(a: [int]) -> int requires len(a) == 3 {
	fill(a, 7)
	assert a[0] == 7
	add(a, 1)
	assert len(a) == 4
	return a[3]
}

@verify
fn two(a: [int], b: [int]) -> int requires len(a) > 0 && len(b) > 0 {
	a[0] = 1
	b[0] = 2
	assert a[0] == 1
	return 0
}

@verify
fn fresh_ok(a: [int]) -> int requires len(a) > 0 {
	let b = [0, 0]
	a[0] = 1
	b[0] = 2
	assert a[0] == 1
	let c = a
	c[0] = 5
	assert a[0] == 5
	return 0
}

@verify
fn flags(n: int) -> bool requires n > 0 && n < 100 {
	let f = array(n, false)
	f[n - 1] = true
	return f[n - 1]
}

fn main() {
	let xs = [1, 5, 3]
	print(sum(xs))
	print(max_of(xs))
	print(search([1, 2, 3], 2))
	print(count_down(5))
	print(uses_fill([0, 0, 0]))
	print(flags(3))
	print(two([1], [2]))
}
FLEDGE
out=$("$fledge" check arrays.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 3 ] || fail "arrays: exactly the three wrong functions: $out"
    echo "$out" | grep -q '`xs\[i\]` may be out of range: not proved, for example with len(xs) = ' || fail "index: $out"
    echo "$out" | grep -q 'decreases n of bad_rec may not go down in this call' || fail "recursion: $out"
    echo "$out" | grep -q 'assert a\[0\] == 1 may fail' || fail "two parameters may be one array: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run arrays.fdg 2>&1)
[ "$out" = "$(printf '9\n5\n1\n0\n1\ntrue\n0')" ] || fail "arrays run: $out"

cat > structs.fdg <<'FLEDGE'
struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}

enum Light { Red, Yellow, Green }

@verify
fn width(r: Range) -> int requires r.hi - r.lo < 1000 ensures result >= 0 {
	return r.hi - r.lo
}

@verify
fn make(a: int, b: int) -> Range requires a <= b ensures result.lo == a {
	return Range { lo: a, hi: b }
}

@verify
fn bad_make(a: int, b: int) -> Range {
	return Range { lo: a, hi: b }
}

@verify
fn grow(r: Range, d: int) requires d >= 0 && r.hi < 1000 && d < 1000 ensures r.hi == old(r.hi) + d {
	r.hi += d
}

@verify
fn shrink(r: Range) {
	r.hi -= 1
}

@verify
fn next(l: Light) -> Light ensures result != l {
	match l {
		Light.Red => { return Light.Green }
		Light.Green => { return Light.Yellow }
		Light.Yellow => { return Light.Red }
	}
	return l
}

@verify
fn wait(l: Light) -> int ensures result > 0 {
	let n = match l {
		Light.Red => 30,
		Light.Yellow => 5,
		_ => 20,
	}
	return n
}

@verify
fn two(a: Range, b: Range) -> int requires a.hi < 100 && b.hi < 100 && a.lo > -100 && b.lo > -100 {
	a.lo = a.hi
	b.lo = b.hi - 1
	assert a.lo == a.hi
	return 0
}

fn main() {
	let r = make(1, 4)
	print(width(r))
	grow(r, 2)
	print(r.hi)
	print(next(Light.Red) == Light.Green)
	print(wait(Light.Yellow))
}
FLEDGE
out=$("$fledge" check structs.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 4 ] || fail "structs: exactly the four wrong places: $out"
    echo "$out" | grep -q 'invariant lo <= hi of Range may fail here: not proved, for example with a = ' || fail "invariant of a literal: $out"
    echo "$out" | grep -q '"at":"31:2-11","source":"r.hi -= 1"' || fail "invariant after a store: $out"
    echo "$out" | grep -q 'assert a.lo == a.hi may fail' || fail "two parameters may be one struct: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run structs.fdg 2>&1)
[ "$out" = "$(printf '3\n6\ntrue\n5')" ] || fail "structs run: $out"

# T?, T! and enums with values: `?`, `??`, `if let`, `match` with names; ensures of a T? or T! hold for a value
cat > results.fdg <<'FLEDGE'
enum Shape { Circle(int), Rect(int, int), Empty }

@verify
fn find(xs: [int], x: int) -> int?
	ensures 0 <= result && result < len(xs)
	ensures xs[result] == x {
	for i in 0..len(xs) {
		if xs[i] == x {
			return i
		}
	}
	return none
}

@verify
fn half(n: int) -> int!
	ensures result * 2 == n {
	if n % 2 != 0 {
		fail("odd")
	}
	return n / 2
}

@verify
fn quarter(n: int) -> int!
	ensures result * 4 == n {
	let h = half(n)?
	return half(h)?
}

@verify
fn at_or(xs: [int], x: int) -> int
	ensures result >= -1 {
	return find(xs, x) ?? -1
}

@verify
fn item(xs: [int], x: int) -> int {
	if let i = find(xs, x) {
		return xs[i]
	} else {
		return 0
	}
}

@verify
fn some_in(xs: [int]) -> bool {
	return len(xs) > 0 && (find(xs, 1) ?? 0) < len(xs) && find(xs, 2) != none
}

@verify
fn side(s: Shape) -> int
	ensures result >= 0 {
	match s {
		Circle(r) => return max(r, 0)
		Rect(w, h) => return max(min(w, h), 0)
		Empty => return 0
	}
}

@verify
fn bigger(n: int) -> int!
	ensures result > n {
	let h = half(n)?
	return h
}

@verify
fn wrong(xs: [int]) -> int {
	let i = find(xs, 3) ?? 5
	return xs[i]
}

fn main() {
	print(at_or([4, 5], 5))
	print(item([4, 5], 5))
	print(some_in([1, 2]))
	print(quarter(8) ?? 0)
	print(side(Rect(3, 2)))
	print(side(Circle(-1)))
}
FLEDGE
out=$("$fledge" check results.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 2 ] || fail "results: exactly the two wrong places: $out"
    echo "$out" | grep -q 'ensures result > n of bigger may fail at the return on line 65: not proved, for example with n = 0' || fail "ensures of a T!: $out"
    echo "$out" | grep -q '`xs\[i\]` may be out of range' || fail "a value of ??: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run results.fdg 2>&1)
[ "$out" = "$(printf '1\n5\ntrue\n2\n2\n0')" ] || fail "results run: $out"

# value structs: copies, stores to fields of a variable, also nested, and their invariants
cat > values.fdg <<'FLEDGE'
value struct V {
	x: int
	y: int
}

value struct Span {
	lo: V
	hi: V
	invariant lo.x <= hi.x
}

@verify
fn add(a: V, b: V) -> V
	requires abs(a.x) < 1000 && abs(b.x) < 1000 && abs(a.y) < 1000 && abs(b.y) < 1000
	ensures result.x == a.x + b.x {
	return V { x: a.x + b.x, y: a.y + b.y }
}

@verify
fn moved(v: V, n: int) -> V
	requires n >= 0 && n < 100 && v.x >= 0 && v.x < 1000
	ensures result.x == v.x + n && result.y == v.y {
	var w = v
	for i in 0..n
		invariant w.x == v.x + i && w.y == v.y {
		w.x += 1
	}
	return w
}

@verify
fn own(v: V) -> int
	requires v.x < 100 {
	var a = v
	var b = a
	b.x = 500
	assert a.x < 100
	return a.x + b.x - 500
}

@verify
fn closed(s: Span) -> Span {
	var c = s
	c.lo.x = c.hi.x
	return c
}

@verify
fn broken(s: Span) -> Span
	requires s.hi.x < 1000 {
	var c = s
	c.lo.x = c.hi.x + 1
	return c
}

fn main() {
	print(add(V { x: 1, y: 2 }, V { x: 3, y: 4 }).x)
	print(moved(V { x: 1, y: 2 }, 3).x)
	print(own(V { x: 1, y: 2 }))
	print(closed(Span { lo: V { x: 1, y: 0 }, hi: V { x: 5, y: 0 } }).lo.x)
}
FLEDGE
out=$("$fledge" check values.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 1 ] || fail "value structs: exactly the one wrong place: $out"
    echo "$out" | grep -q 'invariant lo.x <= hi.x of Span may fail here: not proved, for example with s.lo.x = ' || fail "invariant of a value struct: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run values.fdg 2>&1)
[ "$out" = "$(printf '4\n4\n1\n5')" ] || fail "value structs run: $out"

# maps with int and enum keys: literals, m[k], has, get, remove, keys, and two that may be one
cat > maps.fdg <<'FLEDGE'
enum Color { Red, Green, Blue }

@verify
fn squares(n: int) -> {int: int}
	requires n >= 0 && n <= 1000 {
	let m: {int: int} = {}
	for i in 0..n
		invariant len(m) == i
		invariant forall j in 0..i: has(m, j) && m[j] == j * j
		invariant forall j in i..n: !has(m, j) {
		m[i] = i * i
	}
	assert n == 0 || m[n - 1] == (n - 1) * (n - 1)
	return m
}

@verify
fn lookup(m: {int: int}, k: int) -> int
	requires has(m, k)
	ensures result == m[k] {
	return m[k]
}

@verify
fn fill() -> int {
	let m = {1: 10, 2: 20, 1: 30}
	assert len(m) == 2 && m[1] == 30
	remove(m, 2)
	assert len(m) == 1 && !has(m, 2)
	return get(m, 5, 7)
}

@verify
fn named() -> int {
	let m = {Color.Red: "r", Color.Blue: "b"}
	assert has(m, Color.Red) && !has(m, Color.Green)
	let ks = keys(m)
	var n = 0
	for i in 0..len(ks)
		invariant n == i {
		assert has(m, ks[i])
		n += 1
	}
	return n
}

@verify
fn any_key(m: {int: int}, k: int) -> int {
	return m[k]
}

@verify
fn both(a: {int: int}, b: {int: int}) -> int {
	a[1] = 5
	b[1] = 6
	assert a[1] == 5
	return 0
}

fn main() {
	print(len(squares(4)))
	print(lookup({3: 4}, 3))
	print(fill())
	print(named())
}
FLEDGE
out=$("$fledge" check maps.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 2 ] || fail "maps: exactly the two wrong places: $out"
    echo "$out" | grep -q '`m\[k\]` may read a key that is not in the map: not proved, for example with len(m) = 0' || fail "a missing key: $out"
    echo "$out" | grep -q 'assert a\[1\] == 5 may fail' || fail "two parameters may be one map: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run maps.fdg 2>&1)
[ "$out" = "$(printf '4\n4\n7\n2')" ] || fail "maps run: $out"

# globals: in clauses and old(x); a call forgets only the globals that it or what it calls may change
cat > globals.fdg <<'FLEDGE'
var frame = 0
var log: [int] = []

fn bump()
	requires frame >= 0 && frame < 1000
	ensures frame == old(frame) + 1 {
	frame += 1
}

fn note(x: int) {
	push(log, x)
}

fn same(x: int) -> int {
	return x + 0
}

@verify
fn tick() -> int
	requires frame >= 0 && frame < 100
	ensures frame == old(frame) + 2 {
	bump()
	bump()
	return frame
}

@verify
fn kept(n: int) -> int
	requires n >= 0 && n < 50 {
	let before = frame
	let x = same(n)
	assert frame == before
	return x
}

@verify
fn count(n: int)
	requires n >= 0 && n < 100 && frame == 0
	ensures frame == n {
	for i in 0..n
		invariant frame == i {
		frame += 1
	}
}

@verify
fn changed() -> int
	requires frame >= 0 && frame < 100 {
	let before = frame
	note(1)
	bump()
	assert frame == before
	return 0
}

@verify
fn through(n: int) -> int
	requires len(log) == 0 && n >= 0 && n < 100 {
	let a = log
	for i in 0..n
		invariant len(a) == i {
		push(a, i)
	}
	assert len(log) == 0
	return 0
}

fn main() {
	print(tick())
	print(kept(3))
	frame = 0
	count(5)
	print(frame)
	note(2)
	print(len(log))
}
FLEDGE
out=$("$fledge" check globals.fdg 2>&1)
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 2 ] || fail "globals: exactly the two wrong places: $out"
    echo "$out" | grep -q 'assert frame == before may fail: not proved, for example with frame = ' || fail "a call that changes a global: $out"
    echo "$out" | grep -q 'assert len(log) == 0 may fail' || fail "a global array changed through another name: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run globals.fdg 2>&1)
[ "$out" = "$(printf '2\n3\n5\n1')" ] || fail "globals run: $out"

# short functions, `for n` with an invariant and a program without main; what the program deletes is FDG0034
cat > short.fdg <<'FLEDGE'
struct Node {
	v: int
}

struct Kept {
	v: int
}

@verify
fn double(x: int) -> int requires x >= 0 && x < 1000 ensures result == 2 * x = x * 2

@verify
fn twice(x: int) -> int = x * 2

@verify
fn count(n: int) -> int
	requires n >= 0 && n < 100 {
	var s = 0
	for n
		invariant s >= 0 && s < 1000 {
		s = (s + 1) % 1000
	}
	return s
}

@verify
fn read(n: Node) -> int {
	return n.v
}

@verify
fn kept(k: Kept) -> int
	requires k.v < 10
	ensures result < 11 {
	return k.v + 1
}

fn drop(n: Node) {
	delete n
}

let n = Node { v: 1 }
print(double(3))
print(count(3))
print(read(n))
print(kept(Kept { v: 2 }))
drop(n)
FLEDGE
out=$("$fledge" check short.fdg 2>&1)
echo "$out" | grep -q '"code":"FDG0034","message":"a value of a type that the program deletes somewhere' || fail "a struct that the program deletes: $out"
if [ $z3 = 1 ]; then
    n=$(echo "$out" | grep -o '"code":"FDG0033"' | wc -l | tr -d ' ')
    [ "$n" = 1 ] || fail "short: exactly the one wrong place: $out"
    echo "$out" | grep -q '`x \* 2` may leave the int range' || fail "a short function: $out"
fi
out=$(FLEDGE_VERIFY=off "$fledge" run short.fdg 2>&1)
[ "$out" = "$(printf '6\n3\n1\n3')" ] || fail "short run: $out"

cat > unsup.fdg <<'FLEDGE'
@verify
fn size(m: {str: int}) -> int {
	return len(m)
}
fn main() {
	print(size({"a": 1}))
}
FLEDGE
out=$("$fledge" check unsup.fdg 2>&1)
echo "$out" | grep -q '"code":"FDG0034"' || fail "maps are not supported yet: $out"

out=$(FLEDGE_Z3=/nonexistent/z3 "$fledge" check ok.fdg 2>&1) || fail "without z3 the program still checks: $out"
echo "$out" | grep -q 'FDG2112' || fail "without z3: FDG2112: $out"
out=$(FLEDGE_Z3=/nonexistent/z3 "$fledge" run ok.fdg 2>/dev/null)
[ "$out" = "$(printf '4\n45\n6')" ] || fail "without z3 the program runs: $out"

# loop clauses are names elsewhere, and change nothing without @verify
cat > names.fdg <<'FLEDGE'
fn main() {
	let invariant = 3
	var decreases = 0
	for i in 0..invariant
		invariant i >= 0 {
		decreases += i
	}
	print(decreases)
}
FLEDGE
out=$("$fledge" run names.fdg 2>&1)
[ "$out" = "3" ] || fail "loop clauses as names: $out"

out=$("$fledge" check names.fdg 2>&1) || fail "check: $out"
cp ok.fdg fmt.fdg && "$fledge" fmt fmt.fdg >/dev/null
grep -q "^$(printf '\t\t')invariant r>=0&&r\*r<=n$" fmt.fdg || fail "fmt indents loop clauses below the head: $(sed -n 6,8p fmt.fdg)"
echo "@verify struct P { x: int }" > attr.fdg; echo 'fn main() { }' >> attr.fdg
out=$("$fledge" check attr.fdg 2>&1)
echo "$out" | grep -q 'FDG0015' || fail "@verify on a struct: $out"

[ $z3 = 1 ] || echo "SKIP proofs: no z3 (spec/verify.md)"
[ $bad = 0 ] && echo "verify: ok"
exit $bad
