#!/bin/bash
# gcc 15 and 16 lose the value of an argument in their pass ipa-bit-cp (gcc_flags in src/lib.rs): release builds, the kept C
# and the runtime are compiled without it. The program was found by random tests on Windows.
# Usage: tests/gcc_bits.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL gcc_bits $*"; bad=1; }
cat > p.fdg <<'F'
fn main() {
	let v = vec3(1.0, -2.0, 3.0)
	let points = array(4097, v)
	push(points, v)
	print(len(points), points[4096].y, points[4097].z)
	let empty = array(0, v)
	push(empty, v)
	print(len(empty))
}
F
want=$("$fledge" run p.fdg)
[ "$want" = $'4098 -2.0 3.0\n1' ] || fail "run prints $want"
# with gcc alone on PATH, where there is one
"$fledge" build --release --emit-c p.c p.fdg -o p > log 2>&1 || fail "build: $(head -c 300 log)"
[ "$(./p)" = "$want" ] || fail "release prints $(./p 2>&1 | head -c 300)"
gcc=$(command -v gcc)
if [ -z "$gcc" ] || gcc --version | grep -qi clang; then
    echo "SKIP gcc_bits: no gcc"
    exit $bad
fi
echo "gcc_bits with $(gcc --version | head -1)"
for o in -O1 -O2 -O3; do
    gcc $o -w p.c -o q -lm -pthread || { fail "gcc $o does not build the kept C"; continue; }
    [ "$(./q)" = "$want" ] || fail "the kept C with gcc $o prints $(./q 2>&1 | head -c 300)"
done
if [ "$(uname)" = Linux ]; then # the only compiler on PATH, as on a system without clang
    mkdir bin && ln -s /usr/bin/* bin/ 2> /dev/null
    rm -f bin/clang bin/cc bin/gcc
    ln -s "$gcc" bin/gcc && ln -s "$gcc" bin/cc
    PATH=$dir/bin FLEDGE_CACHE=off "$fledge" build --release p.fdg -o g > log 2>&1 || fail "build with gcc alone: $(head -c 300 log)"
    [ "$(./g)" = "$want" ] || fail "release with gcc alone prints $(./g 2>&1 | head -c 300)"
fi
exit $bad
