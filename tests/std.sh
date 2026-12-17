#!/bin/bash
# Errors of the standard modules that only the compiler finds. Their other tests are tests/ok/std_*.fdg.
# Usage: tests/std.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cd "$dir" || exit 1

# json.read and json.write of types they cannot handle are compile errors
cat > bad.fdg <<'X'
use json
struct P {
    _x: int
}
enum E { A(int), B }
struct Q {
    e: E
}
fn main() {
    let q = json.read(P, "{}")
    let w = json.write(Q { e: B })
}
X
out=$("$fledge" check bad.fdg)
echo "$out" | grep -qF 'json cannot reach `_x` of `P`' || fail "private field: $out"
echo "$out" | grep -qF '`E` has values' || fail "enum with values: $out"
printf 'use json\nfn main() {\n    let z = json.read(5, "")\n}\n' > bad.fdg
"$fledge" check bad.fdg | grep -qF 'the first argument of `json.read` is a type' || fail "not a type"
# a file json.fdg of the program is no standard module: no json.read there
printf 'fn write(x: int) -> str {\n    return "mine"\n}\n' > json.fdg
printf 'use json\nfn main() {\n    print(json.write(1))\n}\n' > mine.fdg
[ "$("$fledge" run mine.fdg)" = mine ] || fail "own json.fdg"

# cli.parse prints the help, or the error to stderr, and exits
printf 'use cli\nfn main() {\n    let o = cli.options("t", "about")\n    cli.arg(o, "x", "")\n    print(cli.parse(o).values["x"])\n}\n' > c.fdg
"$fledge" build c.fdg -o c > /dev/null || fail "build cli"
[ "$(./c a)" = a ] || fail "cli arg"
./c --help > out 2> err; [ $? = 0 ] && grep -q '^about$' out && [ ! -s err ] || fail "cli help"
./c > out 2> err; [ $? = 2 ] && [ ! -s out ] && grep -q '^t: missing X$' err || fail "cli error"
exit $bad
