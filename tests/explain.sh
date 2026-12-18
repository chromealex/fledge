#!/bin/bash
# `fledge explain`: every code the compiler or runtime can give has an entry in spec/codes.md, whose wrong example
# gives exactly that code and whose right example compiles and runs (tools/explain_check.py), and the command
# takes FDG0003, 0003, 3 or JSON on standard input.
# Usage: tests/explain.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

python3 tools/explain_check.py "$fledge" || bad=1

want=$(sed -n '/^## FDG0003 /,/^fledge fix:/p' spec/codes.md)
[ -n "$want" ] || fail "no entry FDG0003"
for a in FDG0003 fdg0003 0003 3; do
    [ "$("$fledge" explain "$a")" = "$want" ] || fail "fledge explain $a"
done
# JSON of a command on standard input: one entry per code, in order, each once
printf 'fn main() {\n\tlet mut n = lenght("ab");\n\tprint(n)\n}\n' > "$tmp/a.fdg"
out=$("$fledge" check "$tmp/a.fdg" | "$fledge" explain)
[ "$(echo "$out" | grep '^## FDG' | cut -c4-10 | tr '\n' ' ')" = "FDG0003 FDG0005 " ] || fail "check | explain: $out"
out=$("$fledge" explain 1002 2001)
[ "$(echo "$out" | grep -c '^## FDG')" = 2 ] || fail "explain of two codes: $out"
# errors: exit code 2
out=$("$fledge" explain FDG0999 2>&1); [ $? = 2 ] && echo "$out" | grep -q FDG0016 || fail "unknown code: $out"
out=$("$fledge" explain x12 2>&1); [ $? = 2 ] || fail "not a code: $out"
out=$(echo '{"ok":true}' | "$fledge" explain 2>&1); [ $? = 2 ] || fail "input without a code: $out"
"$fledge" --help | grep -q 'fledge explain' || fail "help has no explain"

[ $bad = 0 ] && echo "explain ok"
exit $bad
