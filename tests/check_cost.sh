#!/bin/bash
# What `fledge check` costs, in instructions, on generated programs: at most 5% more than the compiler of the reference
# commit in tests/check_cost.txt, measured in the same run, the two in turn. The instructions that one binary
# retires change by up to a tenth with the state of the machine (22 December: 262 and 290 thousand for the same
# compiler two hours apart), the ratio of two binaries run in turn does not. Only on a Mac with Apple silicon: other
# systems count differently, and Linux and Windows do not count for everyone.
# The reference: CHECK_COST_REF=path to its fledge, else target/check_cost_ref/COMMIT/release/fledge, which this
# script builds the first time (a worktree of that commit, about 10 minutes); on CI it says SKIP instead, and
# `tests/check_cost.sh --build-ref` only builds it, as a step of its own whose result CI keeps in its cache.
# Usage: tests/check_cost.sh [path to fledge]; UPDATE=1 makes the commit of this checkout the reference. Do that
# after a change that makes check cheaper, or with the reason in the commit when it has to cost more.
build_only=
[ "$1" = --build-ref ] && { build_only=1; shift; }
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
table=$root/tests/check_cost.txt
if [ "$(uname -sm)" != "Darwin arm64" ]; then
    echo "SKIP check_cost.sh: not a Mac with Apple silicon"
    exit 0
fi
if [ -n "$UPDATE" ]; then
    c=$(git -C "$root" rev-parse --short=12 HEAD) || exit 1
    printf 'ref %s\n' "$c" > "$table"
    echo "check_cost: the reference is now $c"
    exit 0
fi
commit=$(awk '$1 == "ref" { print $2 }' "$table")
[ -n "$commit" ] || { echo "FAIL tests/check_cost.txt names no reference commit (ref COMMIT)"; exit 1; }
ref=${CHECK_COST_REF:-$root/target/check_cost_ref/$commit/release/fledge}
if [ ! -x "$ref" ]; then
    [ -z "$CHECK_COST_REF" ] || { echo "FAIL CHECK_COST_REF=$CHECK_COST_REF is not a program"; exit 1; }
    [ -n "$CI" ] && [ -z "$build_only" ] && { echo "SKIP check_cost.sh: the compiler of the reference $commit is not in the cache of CI (tests/check_cost.sh --build-ref builds it)"; exit 0; }
    command -v cargo > /dev/null || { echo "SKIP check_cost.sh: no compiler of the reference $commit and no cargo to build it"; exit 0; }
    git -C "$root" cat-file -e "$commit^{commit}" 2> /dev/null || git -C "$root" fetch -q origin "$commit" ||
        { echo "FAIL check_cost.sh: commit $commit of the reference is not in this clone"; exit 1; }
    wt=$(mktemp -d)
    git -C "$root" worktree add -q --detach "$wt/src" "$commit" || { echo "FAIL check_cost.sh: no worktree of $commit"; exit 1; }
    echo "check_cost: building the compiler of the reference $commit (once)"
    (cd "$wt/src" && CARGO_TARGET_DIR="$root/target/check_cost_ref/$commit" cargo build --release -q --bin fledge) > "$wt/log" 2>&1
    built=$?
    git -C "$root" worktree remove --force "$wt/src"
    [ $built = 0 ] || { tail -20 "$wt/log"; rm -rf "$wt"; echo "FAIL check_cost.sh: the reference $commit does not build"; exit 1; }
    rm -rf "$wt"
fi
[ -n "$build_only" ] && { echo "check_cost: the compiler of the reference $commit is $ref"; exit 0; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
# the runners of CI have other versions of macOS, whose allocator costs a little more or less
most=$([ -n "$CI" ] && echo 15 || echo 5)

# 900 functions, so that check stays on one thread; named g0, g1...: f16 is a type of shaders, and a call of it
# would make the program one with shaders: plain, with inline functions, with indexes, with all of it
# (also contracts, strings, matches, maps and structs)
python3 - "$dir" <<'PY' || exit 1
import sys
for kind in ["plain", "inline", "index", "mixed"]:
    o = []
    for i in range(900):
        k, b = i % 7, "\tlet xs = [n, %d, d, 4]\n\tvar s = %d\n" % (i % 7, i)
        req = ""
        if kind in ("index", "mixed"):
            b += "\tfor j in 0..len(xs) {\n\t\ts += xs[j]*%d\n\t}\n\tif len(xs)>2 {\n\t\ts += xs[2]\n\t}\n" % k
        else:
            b += "\tfor x in xs {\n\t\ts += x*%d\n\t}\n" % k
        if kind in ("inline", "mixed"):
            b += "\tlet g: fn(int) -> int = x => x+n+%d\n\ts += g(d)\n" % k
        if kind == "mixed" and k == 1:
            req = " requires d>=0"
        if kind == "mixed" and k == 2:
            b += '\tlet m: {str: P} = {"a": P { x: n, name: $"p{d}" }}\n\tlet p = get(m, "a", P { x: 1, name: "" })\n\ts += p.x+len(p.name)\n'
        if kind == "mixed" and k == 3:
            b += "\ts += match d {\n\t\t0 => 1\n\t\t1 => n\n\t\t_ => len(str(d))\n\t}\n"
        call = "g%d(n, d-1)" % (i - 1) if i else "n"
        o.append("fn g%d(n: int, d: int) -> int%s {\n\tif d<=0 {\n\t\treturn n\n\t}\n%s\treturn s%%1000+%s\n}\n" % (i, req, b, call))
    text = "struct P {\n\tx: int\n\tname: str\n}\n\n" + "\n".join(o) + "\nfn main() {\n\tprint(g899(1, 3))\n}\n"
    open("%s/%s.fdg" % (sys.argv[1], kind), "w").write(text)
PY

# the least of some runs of each
count() { /usr/bin/time -l "$1" check "$2" 2>&1 > /dev/null | awk '/instructions retired/ { print int($1 / 1000) }'; }
bad=0
for kind in plain inline index mixed; do
    out=$("$fledge" check "$dir/$kind.fdg") || { echo "FAIL $kind: $(echo "$out" | head -c 400)"; bad=1; continue; }
    now= old=
    for _ in 1 2 3 4 5; do
        a=$(count "$ref" "$dir/$kind.fdg")
        b=$(count "$fledge" "$dir/$kind.fdg")
        if [ -z "$a" ] || [ -z "$b" ]; then
            echo "SKIP check_cost.sh: this Mac does not count instructions"
            exit 0
        fi
        [ -z "$old" ] || [ "$a" -lt "$old" ] && old=$a
        [ -z "$now" ] || [ "$b" -lt "$now" ] && now=$b
    done
    echo "check_cost: \`$kind\` $old -> $now thousand instructions ($(((now * 1000 / old - 1000))) per mille)"
    if [ $((now * 100)) -gt $((old * (100 + most))) ]; then
        echo "FAIL check of the program \`$kind\`: $now thousand instructions, $((now * 100 / old - 100))% more than the $old of the reference $commit (at most $most% are allowed)"
        bad=1
    elif [ $((now * 100)) -lt $((old * 90)) ]; then
        echo "note: check of \`$kind\` became cheaper than at $commit, $old -> $now thousand instructions; UPDATE=1 tests/check_cost.sh keeps that"
    fi
done
[ $bad = 0 ] && echo "check_cost: all passed (against $commit)"
exit $bad
