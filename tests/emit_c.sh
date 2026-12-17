#!/bin/bash
# `build --release --emit-c FILE` keeps the generated C, which builds the same program.
# Usage: tests/emit_c.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
printf 'fn main() {\n    print(6 * 7)\n}\n' > p.fdg
"$fledge" build --release --emit-c p.c p.fdg -o p > /dev/null || fail "build with --emit-c"
[ "$(./p)" = 42 ] || fail "program"
grep -q 'int main(int argc' p.c || fail "no C in p.c"
cc -O1 -w p.c -o q -lm -pthread && [ "$(./q)" = 42 ] || fail "the kept C does not build the same program"
"$fledge" build --emit-c p.c p.fdg -o p | grep -q FDG0000 || fail "--emit-c without --release"
"$fledge" build --release p.fdg --emit-c | grep -q "needs a file name" || fail "--emit-c without a file"
exit $bad
