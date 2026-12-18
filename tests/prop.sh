#!/bin/bash
# Property tests (`use prop`, src/prop.rs): failing cases shrink to small values, the same in the JIT, the bytecode
# interpreter and the closure interpreter; --seed repeats a run, --cases and prop.cases set the count; output of
# the many cases stays quiet; prop.assume; errors of prop.any. Generators in all modes: tests/ok/std_prop.fdg.
# Usage: tests/prop.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

cat > "$dir/bugs.fdg" <<'EOF'
use prop

struct Point {
	x: int
	y: int
}

enum Tree {
	Leaf(int)
	Pair(Tree, Tree)
}

// drops repeated items
fn my_sort(xs: [int]) -> [int] {
	let a = copy(xs)
	sort(a)
	return unique(a)
}

test "sort keeps the length" {
	let xs = prop.any([int])
	assert len(my_sort(xs)) == len(xs)
}

test "no Z" {
	let s = prop.any(str)
	assert !contains(s, "Z")
}

test "points" {
	let p = prop.any(Point)
	assert p.x < 1000 || p.y < 5
}

test "no pairs" {
	let t = prop.any(Tree)
	match t {
		Pair(_, _) => assert false
		Leaf(_) => {}
	}
}

test "index" {
	let xs = prop.any([str])
	let i = prop.int(0, 30)
	assert len(xs[i]) >= 0
}

test "plain" {
	assert 1 + 1 == 2
}
EOF

# 1. the shrunk cases, the same in all three ways to run tests
want='["[0, 0]"] ["\"Z\""] ["Point { x: 1000, y: 5 }"] ["Pair(Leaf(0), Leaf(0))"] ["[]","0"]'
for seed in 1 2 7; do
    out=$("$fledge" test --seed $seed "$dir/bugs.fdg" 2>/dev/null)
    [ $? = 1 ] || fail "exit code of failing property tests"
    inputs=$(echo "$out" | python3 -c 'import json,sys; print(" ".join(json.dumps(t["input"],separators=(",",":")) for t in json.load(sys.stdin)["tests"]))')
    [ "$inputs" = "$want" ] || fail "seed $seed shrinks to $inputs, not $want"
    echo "$out" | grep -q '"passed":1,"failed":5' || fail "seed $seed counts: $out"
    echo "$out" | grep -q "\"seed\":$seed,\"case\":[0-9]*,\"shrinks\":[0-9]*" || fail "seed $seed fields: $out"
    echo "$out" | grep -q '"name":"index","ok":false,"error":{"code":"FDG1001"' || fail "seed $seed: runtime errors shrink too: $out"
    out2=$("$fledge" test --interpret --seed $seed "$dir/bugs.fdg" 2>/dev/null)
    [ "$out" = "$out2" ] || fail "seed $seed: --interpret differs: $out2"
    out3=$(FLEDGE_TREE=1 "$fledge" test --interpret --seed $seed "$dir/bugs.fdg" 2>/dev/null)
    [ "$out" = "$out3" ] || fail "seed $seed: FLEDGE_TREE=1 --interpret differs: $out3"
    out4=$("$fledge" test --seed $seed "$dir/bugs.fdg" 2>/dev/null)
    [ "$out" = "$out4" ] || fail "seed $seed: a second run differs: $out4"
done

# 2. without --seed a run takes a new seed, and passing it back gives the same report
out=$("$fledge" test "$dir/bugs.fdg" 2>/dev/null)
seed=$(echo "$out" | grep -o '"seed":[0-9]*' | head -1 | cut -d: -f2)
[ -n "$seed" ] || fail "no seed in $out"
again=$("$fledge" test --seed "$seed" "$dir/bugs.fdg" 2>/dev/null)
[ "$out" = "$again" ] || fail "--seed $seed does not repeat: $out / $again"

# 3. the number of cases: default 100, --cases, prop.cases; passing tests show it with --all only
cat > "$dir/count.fdg" <<'EOF'
use prop

test "default" {
	let x = prop.any(int)
	assert x == x
}

test "own count" {
	prop.cases(250)
	let x = prop.any(bool)
	assert x || !x
}

test "assume" {
	let x = prop.int(0, 9)
	prop.assume(x % 3 == 0)
	assert x % 3 == 0
}

test "plain" {
	assert true
}
EOF
out=$("$fledge" test --all "$dir/count.fdg")
[ "$out" = '{"ok":true,"passed":4,"failed":0,"tests":[{"name":"default","ok":true,"cases":100},{"name":"own count","ok":true,"cases":250},{"name":"assume","ok":true,"cases":100},{"name":"plain","ok":true}]}' ] || fail "cases: $out"
out=$("$fledge" test --all --cases 7 "$dir/count.fdg")
echo "$out" | grep -q '"name":"default","ok":true,"cases":7}' || fail "--cases 7: $out"
echo "$out" | grep -q '"name":"own count","ok":true,"cases":250}' || fail "prop.cases over --cases: $out"
out=$("$fledge" test "$dir/count.fdg")
[ "$out" = '{"ok":true,"passed":4,"failed":0}' ] || fail "short report: $out"
out=$("$fledge" test --interpret --all --cases 7 "$dir/count.fdg")
echo "$out" | grep -q '"name":"default","ok":true,"cases":7}' || fail "--interpret --cases 7: $out"

# 4. a test that drops nearly every case fails
cat > "$dir/drop.fdg" <<'EOF'
use prop

test "drops all" {
	let x = prop.any(int)
	prop.assume(x == 12345)
}
EOF
out=$("$fledge" test --seed 3 "$dir/drop.fdg")
echo "$out" | grep -q '"message":"prop.assume dropped [0-9]* cases and kept 0' || fail "assume: $out"
# outside `fledge test` a dropped case stops the program
printf 'use prop\nfn main() {\n\tprop.assume(false)\n}\n' > "$dir/main.fdg"
"$fledge" run "$dir/main.fdg" >/dev/null 2>&1
[ $? = 101 ] || fail "prop.assume(false) in main"

# 5. only the first case and the shrunk one print
cat > "$dir/print.fdg" <<'EOF'
use prop

test "passes" {
	let x = prop.int(0, 100)
	print("pass " + str(x))
}

test "fails" {
	let x = prop.int(0, 100)
	print("fail " + str(x))
	assert x < 50
}
EOF
"$fledge" test --seed 4 "$dir/print.fdg" >"$dir/out" 2>"$dir/err"
[ "$(grep -c pass "$dir/err")" = 1 ] || fail "output of passing cases: $(cat "$dir/err")"
[ "$(grep -c fail "$dir/err")" -le 2 ] && [ "$(tail -1 "$dir/err")" = "fail 50" ] || fail "output of failing cases: $(cat "$dir/err")"
grep -q '"input":\["50"\]' "$dir/out" || fail "shrinks to 50: $(cat "$dir/out")"

# 6. errors
cat > "$dir/bad.fdg" <<'EOF'
use prop

struct _Hidden {
	x: int
}

struct F {
	f: fn(int) -> int
}

test "a" {
	let h = prop.any(_Hidden)
	let f = prop.any(F)
}
EOF
out=$("$fledge" check "$dir/bad.fdg")
echo "$out" | grep -q 'prop.any cannot reach `_Hidden`, which is private' || fail "private: $out"
echo "$out" | grep -q 'prop.any cannot make a function value' || fail "fn: $out"
printf 'use prop\ntest "a" {\n\tlet x = prop.any(1)\n\tlet y = prop.any(int, 2)\n}\n' > "$dir/args.fdg"
out=$("$fledge" check "$dir/args.fdg")
echo "$out" | grep -q 'the first argument of `prop.any` is a type: prop.any(User)' || fail "not a type: $out"
echo "$out" | grep -q '`prop.any` takes 1 argument(s), got 2: prop.any(Type)' || fail "arguments: $out"
out=$("$fledge" run --seed 3 "$dir/main.fdg" 2>&1)
echo "$out" | grep -q 'works only with test' || fail "--seed with run: $out"
out=$("$fledge" test --cases 0 "$dir/count.fdg" 2>&1)
echo "$out" | grep -q 'needs a number' || fail "--cases 0: $out"

[ $bad = 0 ] && echo "prop tests passed"
exit $bad
