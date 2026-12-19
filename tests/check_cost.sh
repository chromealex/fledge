#!/bin/bash
# What `fledge check` costs, in instructions, on generated programs: at most 5% more than tests/check_cost.txt says.
# Instructions do not depend on how busy the machine is. Only on a Mac with Apple silicon: other systems count
# differently, and Linux and Windows do not count for everyone.
# Usage: tests/check_cost.sh [path to fledge]; UPDATE=1 writes the numbers of this compiler into the table. Write them
# after a change that makes check cheaper, or with the reason in the commit when it has to cost more.
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
table=$(cd "$(dirname "$0")" && pwd)/check_cost.txt
if [ "$(uname -sm)" != "Darwin arm64" ]; then
    echo "SKIP check_cost.sh: not a Mac with Apple silicon"
    exit 0
fi
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
# the runners of CI have other versions of macOS, whose allocator costs a little more or less
most=$([ -n "$CI" ] && echo 15 || echo 5)

# 900 functions, so that check stays on one thread: plain, with inline functions, with indexes, with all of it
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
        call = "f%d(n, d-1)" % (i - 1) if i else "n"
        o.append("fn f%d(n: int, d: int) -> int%s {\n\tif d<=0 {\n\t\treturn n\n\t}\n%s\treturn s%%1000+%s\n}\n" % (i, req, b, call))
    text = "struct P {\n\tx: int\n\tname: str\n}\n\n" + "\n".join(o) + "\nfn main() {\n\tprint(f899(1, 3))\n}\n"
    open("%s/%s.fdg" % (sys.argv[1], kind), "w").write(text)
PY

bad=0
new=
for kind in plain inline index mixed; do
    out=$("$fledge" check "$dir/$kind.fdg") || { echo "FAIL $kind: $(echo "$out" | head -c 400)"; bad=1; continue; }
    # the least of 5 runs
    now=$(for _ in 1 2 3 4 5; do /usr/bin/time -l "$fledge" check "$dir/$kind.fdg" 2>&1 > /dev/null | awk '/instructions retired/ { print int($1 / 1000) }'; done | sort -n | head -1)
    if [ -z "$now" ]; then
        echo "SKIP check_cost.sh: this Mac does not count instructions"
        exit 0
    fi
    new="$new$kind $now
"
    old=$(awk -v k=$kind '$1 == k { print $2 }' "$table" 2> /dev/null)
    [ -n "$UPDATE" ] && { echo "$kind: ${old:-none} -> $now thousand instructions"; continue; }
    if [ -z "$old" ] || [ $((now * 100)) -gt $((old * (100 + most))) ]; then
        echo "FAIL check of the program \`$kind\`: $now thousand instructions, $((now * 100 / ${old:-1} - 100))% more than the ${old:-0} of tests/check_cost.txt (at most $most% are allowed)"
        bad=1
    elif [ $((now * 100)) -lt $((old * 90)) ]; then
        echo "note: check of \`$kind\` became cheaper, $old -> $now thousand instructions; UPDATE=1 tests/check_cost.sh keeps that"
    fi
done
[ -n "$UPDATE" ] && [ $bad = 0 ] && printf '%s' "$new" > "$table"
[ $bad = 0 ] && echo "check_cost: all passed"
exit $bad
