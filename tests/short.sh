#!/bin/bash
# Short forms (spec/short.md): scripts of several files in all four modes, the errors, and fmt.
# The forms themselves are in tests/ok/short_forms.fdg.
# Usage: tests/short.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

# a used file's statements are its own main: they do not run when another file is the program
cat > lib.fdg <<'FLEDGE'
var count = 0
fn twice(x: int) -> int = x*2
fn hit() {
	count += 1
}
print("lib alone")
FLEDGE
cat > app.fdg <<'FLEDGE'
use lib
let n = 21
lib.hit()
print(lib.twice(n))
print(lib.count)
FLEDGE
want=$(printf '42\n1')
[ "$("$fledge" run app.fdg 2>&1)" = "$want" ] || fail "run: $("$fledge" run app.fdg 2>&1)"
[ "$("$fledge" run --interpret app.fdg 2>&1)" = "$want" ] || fail "run --interpret: $("$fledge" run --interpret app.fdg 2>&1)"
for mode in "" --release; do
	"$fledge" build $mode app.fdg -o app > log 2>&1 || fail "build $mode: $(cat log)"
	[ "$(./app 2>&1)" = "$want" ] || fail "build $mode: $(./app 2>&1)"
done
[ "$("$fledge" run lib.fdg 2>&1)" = "lib alone" ] || fail "lib alone: $("$fledge" run lib.fdg 2>&1)"

# errors: each file gives this code and this text
err() {
	printf "$2" > e.fdg
	out=$("$fledge" check e.fdg 2>&1)
	echo "$out" | grep -q "\"code\":\"$1\"" && echo "$out" | grep -qF -- "$3" || fail "$3: $out"
}
err FDG0002 'fn main() {\n\tprint(1)\n}\nprint(2)\n' 'a file with `fn main` has no statements at the top level'
err FDG0006 'let n = 3\nprint(n ? 1 : 2)\n' 'the condition before `?` must be bool, found int'
err FDG0008 'fn sq(x: int) = x*x\nprint(1)\n' 'returns that value only with its type'
err FDG0002 'fn f(b: bool) -> int {\n\treturn b\n\t\t? 1\n\t\t: 2\n}\n' 'write `c ? a : b` on one line, or wrap it in ( )'
# `x?` still passes on a none
printf 'fn g(n: int) -> int? = n>0 ? n : none\nfn h(n: int) -> int? {\n\tlet v = g(n)?\n\treturn v+1\n}\nprint(h(2) ?? 0)\nprint(h(0) ?? 0)\n' > q.fdg
[ "$("$fledge" run q.fdg 2>&1)" = "$(printf '3\n0')" ] || fail "x? with c ? a : b: $("$fledge" run q.fdg 2>&1)"

# fmt keeps the blanks of `c ? -1 : 1`, so that the `?` is not read as the one of `x?`
printf 'fn s(x: int) -> int = x<0 ? -1 : 1\nprint(s(-5))\n' > f.fdg
cp f.fdg f0.fdg
"$fledge" fmt f.fdg > /dev/null
cmp -s f.fdg f0.fdg || fail "fmt changed $(cat f.fdg)"
[ "$("$fledge" run f.fdg 2>&1)" = "-1" ] || fail "fmt: $("$fledge" run f.fdg 2>&1)"

[ $bad = 0 ] && echo "short: ok"
exit $bad
