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
# compiled by hand without Fledge's flags, a * b + c still has two roundings: the last bits are those of `fledge run`
cat > f.fdg <<'F'
fn main() {
	var s = 0.1
	let a = [1.1, 2.3, 3.7, 0.3, 9.1, 1.7]
	for i in 0..1000 {
		s = s*0.999+a[i%6]*1.00001
	}
	print(s)
}
F
want=$("$fledge" run f.fdg)
[ "$want" = 1914.3669566943547 ] || fail "f.fdg prints $want"
"$fledge" build --release --emit-c f.c f.fdg -o f > /dev/null || fail "build f.fdg with --emit-c"
fma=; grep -qw fma /proc/cpuinfo 2>/dev/null && fma=-mfma # x86-64: without it there is nothing to fuse
for cc in cc gcc clang; do
    command -v $cc > /dev/null || { echo "SKIP emit_c with $cc: no $cc"; continue; }
    case "$($cc -dumpmachine)" in *msvc*) echo "SKIP $cc: the kept C needs MinGW on Windows"; continue ;; esac
    rm -f q q.exe
    $cc -O2 $fma -w f.c -o q -lm -pthread || { fail "$cc does not build the kept C"; continue; }
    [ "$(./q)" = "$want" ] || fail "$cc gives other last bits: $(./q), not $want"
done
"$fledge" build --emit-c p.c p.fdg -o p | grep -q FDG0000 || fail "--emit-c without --release"
"$fledge" build --release p.fdg --emit-c | grep -q "needs a file name" || fail "--emit-c without a file"
exit $bad
