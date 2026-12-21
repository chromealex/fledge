#!/bin/bash
# Proof of contracts (spec/verify.md): @verify functions whose contracts hold build; a clause that may fail is
# FDG0033 with values; what this version cannot prove is FDG0034; without z3 the warning FDG2112, and the program
# still runs; loop clauses parse and do not change programs without @verify.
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

cat > unsup.fdg <<'FLEDGE'
@verify
fn first(xs: [int]) -> int {
	return xs[0]
}
fn main() {
	print(first([1]))
}
FLEDGE
out=$("$fledge" check unsup.fdg 2>&1)
echo "$out" | grep -q '"code":"FDG0034"' || fail "arrays are not supported yet: $out"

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
