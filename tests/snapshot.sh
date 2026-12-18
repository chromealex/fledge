#!/bin/bash
# Checks snapshot tests, `snap(name, x)`: the file it writes, --update, CI mode and diffs, in all four modes
# (test and run with machine code, the interpreter, build and build --release).
# Usage: tests/snapshot.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset CI FLEDGE_SNAP
bad=0
fail() { echo "FAIL $*"; bad=1; }
has() { case "$2" in *"$1"*) ;; *) fail "$3: wants $1, got: $(head -c 600 <<<"$2")" ;; esac }

cat > shapes.fdg <<'FLEDGE'
struct Point {
	x: int
	y: int
}
FLEDGE
cat > p.fdg <<'FLEDGE'
use json
use shapes

enum Color { Red, Green }
enum Shape { Circle(f64), Rect(f64, f64), Dot }
struct Item {
	name: str
	price: f64
	tags: [str]
	color: Color
	at: shapes.Point
	_cache: int
}
struct Pair[A, B] {
	a: A
	b: [B]
}

fn items(price: f64) -> [Item] {
	return [
		Item { name: "tea", price: 1.5, tags: ["hot", "say \"hi\"\n\tok"], color: Red, at: shapes.Point { x: 1, y: 2 }, _cache: 7 },
		Item { name: "jam", price: price, tags: [], color: Green, at: shapes.Point { x: 3, y: 4 }, _cache: 8 }
	]
}

fn half(n: int) -> int! {
	if n % 2 != 0 {
		fail("odd")
	}
	return n / 2
}

fn snap_all[T](name: str, x: T) {
	snap(name, x)
}

test "values" {
	snap("int", 42)
	snap("floats", [0.1 + 0.2, 1.0, -0.0, 1e300, f64(f32(0.1))])
	snap("text", "line 1\n--- not a header\n\\ backslash\n")
	snap("empty", "")
	snap("items", items(3.5))
	snap("shapes", [Circle(1.0), Rect(2.0, 3.0), Dot])
	let none_int: int? = none
	let five: int? = 5
	snap("optional", [none_int, five])
	snap("results", [half(2), half(3)])
	snap("pair", Pair { a: 1, b: ["x"] })
	snap_all("generic", {"k": true})
	let v = json.parse("{\"name\": \"tea\", \"tags\": [1, 2], \"note\": \"a long text that does not fit in one line of the file\"}")?
	snap("json", v)
}

test "map order does not matter" {
	let a: {str: int} = {}
	a["b"] = 2
	a["a"] = 1
	let b: {str: int} = {}
	b["a"] = 1
	b["b"] = 2
	snap("map", a)
	snap("map", b)
}

fn main() {
	let a = args()
	var price = 3.5
	if len(a) > 0 {
		price = f64(a[0])
	}
	snap("items", items(price))
	if len(a) > 1 {
		snap(a[1], 1)
	}
	print("ok")
}
FLEDGE

want=$(cat <<'SNAP'
# snapshots of snap(...) in p.fdg; `fledge test --update` rewrites them

--- int
42

--- floats
[0.30000000000000004, 1.0, -0.0, 1e+300, 0.10000000149011612]

--- text
line 1
\--- not a header
\\ backslash


--- empty


--- items
[
	Item {
		name: "tea",
		price: 1.5,
		tags: ["hot", "say \"hi\"\n\tok"],
		color: Red,
		at: Point { x: 1, y: 2 }
	},
	Item {
		name: "jam",
		price: 3.5,
		tags: [],
		color: Green,
		at: Point { x: 3, y: 4 }
	}
]

--- shapes
[Circle(1.0), Rect(2.0, 3.0), Dot]

--- optional
[none, 5]

--- results
[ok(1), err("odd")]

--- pair
Pair { a: 1, b: ["x"] }

--- generic
{"k": true}

--- json
{
	"name":"tea",
	"tags":[1,2],
	"note":"a long text that does not fit in one line of the file"
}

--- map
{"a": 1, "b": 2}
SNAP
)

# a missing snapshot is written, outside CI
out=$("$fledge" test p.fdg) || fail "first test: $out"
has '"snapshots":{"written":12,"updated":0}' "$out" "first test"
[ "$(cat __snapshots__/p.snap)" = "$want" ] || fail "snapshot file: $(diff <(echo "$want") __snapshots__/p.snap)"
# then they compare equal, in both ways of `fledge test`
for m in "" --interpret; do
    out=$("$fledge" test $m p.fdg) || fail "test $m: $out"
    [ "$out" = '{"ok":true,"passed":2,"failed":0}' ] || fail "test $m again: $out"
done
[ "$(cat __snapshots__/p.snap)" = "$want" ] || fail "snapshot file changed by a test that passed"

# a value that differs fails with a diff and leaves the file alone
sed 's/snap("items", items(3.5))/snap("items", items(4.5))/' p.fdg > q.fdg
cp __snapshots__/p.snap __snapshots__/q.snap
for m in "" --interpret; do
    out=$("$fledge" test $m q.fdg) && fail "test $m of a changed value passes"
    has '"code":"FDG1022","message":"snapshot `items` differs from __snapshots__/q.snap; if the new value is right: fledge test --update","at":"42","diff":["@@ 11","-\t\tprice: 3.5,","+\t\tprice: 4.5,"]' "$out" "diff $m"
    has '"passed":1,"failed":1' "$out" "counts $m"
done
cmp -s __snapshots__/p.snap __snapshots__/q.snap || fail "a failed snapshot changed the file"
# --update rewrites it, also in CI
out=$(CI=true "$fledge" test --update q.fdg) || fail "test --update: $out"
has '"snapshots":{"written":0,"updated":1}' "$out" "--update"
"$fledge" test q.fdg >/dev/null || fail "test after --update"
grep -q 'price: 4.5' __snapshots__/q.snap || fail "--update did not write the new value"

# CI mode: a missing snapshot fails and is not written
sed 's/snap("int", 42)/snap("int 2", 42)/' p.fdg > r.fdg
cp __snapshots__/p.snap __snapshots__/r.snap
for how in "CI=true" "CI=1" "FLEDGE_SNAP=ci"; do
    out=$(env $how "$fledge" test r.fdg) && fail "$how: a missing snapshot passes"
    has 'snapshot `int 2` is missing in __snapshots__/r.snap, and CI mode writes none: run fledge test --update and commit the file","at":"38","diff":["+42"]' "$out" "$how"
done
out=$("$fledge" test --ci r.fdg) && fail "--ci: a missing snapshot passes"
has 'is missing in' "$out" "--ci"
cmp -s __snapshots__/p.snap __snapshots__/r.snap || fail "CI mode wrote a snapshot"
out=$(CI=false "$fledge" test r.fdg) || fail "CI=false is not CI: $out"
has '"written":1' "$out" "CI=false"

# programs: run, the interpreter, build and build --release check the same file
"$fledge" build p.fdg -o fast >/dev/null || fail "build"
"$fledge" build --release p.fdg -o rel >/dev/null || fail "build --release"
k=0
for run in "$fledge run p.fdg" "$fledge run --interpret p.fdg" ./fast ./rel; do
    k=$((k + 1))
    out=$($run 2>&1) || fail "$run: $out"
    [ "$out" = ok ] || fail "$run: $out"
    out=$($run 4.5 2>&1) && fail "$run: a changed value passes"
    has '{"ok":false,"runtime_error":{"code":"FDG1022","message":"snapshot `items` differs' "$out" "$run 4.5"
    has '"at":"71","diff":["@@ 11","-\t\tprice: 3.5,","+\t\tprice: 4.5,"]}}' "$out" "$run 4.5"
    # a new snapshot is written, outside CI; in CI it stops the program
    name="new $k"
    out=$(FLEDGE_SNAP=ci $run 3.5 "$name" 2>&1) && fail "$run: a missing snapshot passes in CI"
    has "snapshot \`$name\` is missing" "$out" "$run in CI"
    out=$($run 3.5 "$name" 2>&1) || fail "$run: writing a snapshot: $out"
    grep -q -- "--- $name" __snapshots__/p.snap || fail "$run did not write $name"
    $run 3.5 "$name" >/dev/null 2>&1 || fail "$run: the snapshot it wrote differs"
done

# a snapshot that is used twice with another value
cat > twice.fdg <<'FLEDGE'
test "twice" {
	snap("x", 1)
	snap("x", 2)
}
FLEDGE
out=$("$fledge" test twice.fdg) && fail "a name used twice with two values passes"
has '"diff":["@@ 1","-1","+2"]' "$out" "twice"

# errors of the checker
printf 'fn f(x: int) -> int {\n\treturn x\n}\ntest "t" {\n\tsnap("f", f)\n}\n' > e1.fdg
out=$("$fledge" check e1.fdg) && fail "snap of a function is accepted"
has 'snap takes data: numbers, bool, str, arrays, maps, structs and enums; not a function' "$out" "snap of fn"
printf 'struct _P {\n\ta: int\n}\ntest "t" {\n\tsnap("p", _P { a: 1 })\n}\n' > e2.fdg
out=$("$fledge" check e2.fdg) && fail "snap of a private struct is accepted"
has 'snap cannot reach `_P`' "$out" "private"
printf 'test "t" {\n\tsnap(1, 2)\n}\n' > e3.fdg
out=$("$fledge" check e3.fdg) && fail "snap(1, 2) is accepted"
has 'argument 1 of `snap` must be str' "$out" "name"
# a function of the program named snap replaces the built-in
printf 'fn snap(a: str, b: int) {\n\tprint(a)\n}\nfn main() {\n\tsnap("mine", 1)\n}\n' > own.fdg
[ "$("$fledge" run own.fdg)" = mine ] || fail "own snap"
[ ! -e __snapshots__/own.snap ] || fail "own snap wrote a snapshot"

[ $bad = 0 ] && echo "snapshot tests passed"
exit $bad
