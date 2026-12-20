#!/bin/bash
# A generated program of 12k lines (bench/scale/gen.py: 30 modules, generics, closures, threads) gives the same
# output in every mode, its errors are the same in any order of checking, and an edit rebuilds one C unit.
# The check runs its functions on all cores from 300 functions on, so this is where that path is tested.
# Usage: tests/scale.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

python3 "$here/../bench/scale/gen.py" 12000 "$dir/p" > /dev/null || { echo "FAIL gen.py"; exit 1; }
cd "$dir/p" || exit 1
[ "$("$fledge" check main.fdg)" = '{"ok":true}' ] || fail "check"
"$fledge" run main.fdg > "$dir/want" 2>&1 || fail "run"
"$fledge" run --interpret main.fdg > "$dir/out" 2>&1; cmp -s "$dir/out" "$dir/want" || fail "run --interpret"
"$fledge" build main.fdg -o "$dir/fast" > /dev/null && "$dir/fast" > "$dir/out" 2>&1; cmp -s "$dir/out" "$dir/want" || fail "build"
export FLEDGE_CACHE="$dir/cache"
"$fledge" build --release main.fdg -o "$dir/rel" > /dev/null && "$dir/rel" > "$dir/out" 2>&1; cmp -s "$dir/out" "$dir/want" || fail "build --release"
t=$("$fledge" test main.fdg)
case "$t" in '{"ok":true,"passed":'*) ;; *) fail "test: $t" ;; esac

# one constant changed: one unit compiled again, and the output follows
f=$(ls */*.fdg | grep -v index | sed -n 20p)
sed -i.bak -E 's/^const SCALE = ([0-9]+)/const SCALE = 1\1/' "$f"
"$fledge" run main.fdg > "$dir/want2" 2>&1
cmp -s "$dir/want2" "$dir/want" && fail "the edit changes nothing"
log=$("$fledge" build --release --time main.fdg -o "$dir/rel" 2>&1)
echo "$log" | grep -q "compile: .* 1 of [0-9]* units" || fail "one unit again: $(echo "$log" | grep compile)"
"$dir/rel" > "$dir/out" 2>&1; cmp -s "$dir/out" "$dir/want2" || fail "build --release after the edit"
mv "$f.bak" "$f"

# errors in many files: the same list, in source order, every time (functions are checked in parallel; a
# function that makes a new generic instance is checked again in order)
n=0
for f in $(ls */*.fdg | grep -v index | awk 'NR%5==0'); do
    n=$((n + 1))
    printf '\nfn broken%d() -> int {\n    let q = missing%d\n    return q\n}\nfn gen%d(x: int) -> int {\n    let p = Pool[str] { items: [] }\n    return pool_add(p, x)\n}\n' $n $n $n >> "$f"
done
"$fledge" check main.fdg > "$dir/e1" 2>&1
for i in 1 2 3; do
    "$fledge" check main.fdg > "$dir/e2" 2>&1; cmp -s "$dir/e1" "$dir/e2" || fail "errors differ between checks"
done
grep -q '"ok":false' "$dir/e1" || fail "errors not found"
[ "$(grep -o 'missing[0-9]*`' "$dir/e1" | tr -d '`' | tr '\n' ' ')" = "$(seq 1 $n | sed 's/^/missing/' | tr '\n' ' ')" ] || fail "errors not in source order: $(head -c 300 "$dir/e1")"
# Cycles and shared generic dependencies, including a failed edit.
mkdir "$dir/graph" && (cd "$dir/graph" && python3 "$here/scale_graph.py" "$fledge") || fail "cyclic imports"
exit $bad
