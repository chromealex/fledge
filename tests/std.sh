#!/bin/bash
# Tests of the standard modules (tests/std/*_test.fdg): fledge test, and the same tests through both builds.
# Usage: tests/std.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
# until `use NAME` finds the standard modules by itself, they stand next to the tests
cp "$here"/../std/*.fdg "$here"/std/*.fdg "$dir"
cd "$dir" || exit 1
for t in "$here"/std/*_test.fdg; do
    n=$(basename "$t" .fdg)
    out=$("$fledge" test "$n.fdg") || fail "test $n: $out"
    python3 "$here/../tools/tests_to_main.py" "$n.fdg" all.fdg
    grep -q '^fn main' all.fdg || { echo 'fn main() {' >> all.fdg; grep -o '^fn t[0-9]*' all.fdg | sed 's/^fn \(.*\)/    \1()/' >> all.fdg; echo '}' >> all.fdg; }
    "$fledge" run all.fdg > run.txt 2>&1 || fail "run $n: $(cat run.txt)"
    for mode in "" --release; do
        "$fledge" build $mode all.fdg -o all > log 2>&1 && ./all > out.txt 2>&1 || fail "build $mode $n: $(head -c 600 log out.txt)"
        cmp -s run.txt out.txt || fail "build $mode $n: output differs from run"
    done
done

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
exit $bad
