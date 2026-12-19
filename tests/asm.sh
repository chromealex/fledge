#!/bin/bash
# The hand-written vector code (NEON, SSE2, AVX2; see the "simd" block of src/runtime.c and std/encoding.c) against
# its C version on random input (tests/asm/fuzz.c), with AddressSanitizer and UBSan when the compiler has them, and
# on x86-64 under Rosetta too when this is an ARM Mac. Then a release build with and without FLEDGE_NO_ASM.
here=$(realpath "$(dirname "$0")")
. "$here/lib/skip.sh"
fledge=${1:-$here/../target/release/fledge}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
{ cat "$here/asm/prelude.h"; sed -n '/---- simd begin/,/---- simd end/p' "$here/../src/runtime.c"; } > "$dir/simd.h"
build() { cc -include "$dir/simd.h" -w "$@" "$here/asm/fuzz.c" -o "$dir/fuzz"; }
run() { "$dir/fuzz" || { echo "FAIL asm fuzz $*"; bad=1; }; }
build -O2 && run -O2 || { echo "FAIL asm fuzz: build"; bad=1; }
if cc_takes cc -fsanitize=address,undefined; then
    build -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=undefined && run sanitizers || { echo "FAIL asm fuzz: build with sanitizers"; bad=1; }
else
    echo "SKIP asm sanitizers: cc has no ASan here"
fi
if [ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] && arch -x86_64 /usr/bin/true 2>/dev/null; then
    # x86-64 code under Rosetta: SSE2 and AVX2 (Rosetta runs AVX2 but hides it from CPUID; fuzz.c is told)
    build -O2 -arch x86_64 && ASM_LEVEL=2 arch -x86_64 "$dir/fuzz" || { echo "FAIL asm fuzz x86_64"; bad=1; }
elif [ "$(uname -s)-$(uname -m)" = Darwin-arm64 ]; then
    echo "SKIP asm x86-64: no Rosetta"
fi
# a release program gives the same with the vector code and without
cat > "$dir/t.fdg" <<'FDG'
use encoding

fn main() {
	var s = ""
	for i in 0..3000 {
		s += chr(i * 7 % 256)
	}
	let b = encoding.base64(s)
	let h = encoding.hex(s)
	print(len(b))
	print(encoding.from_base64(b)? == s)
	print(encoding.from_hex(h)? == s)
	print(len(split(b, "AB")))
	print(find(h, "ff0"))
}
FDG
if "$fledge" build --release "$dir/t.fdg" -o "$dir/t" >/dev/null; then
    a=$("$dir/t"); b=$(FLEDGE_NO_ASM=1 "$dir/t")
    [ -n "$a" ] && [ "$a" = "$b" ] || { echo "FAIL asm: release output differs without the vector code: $a / $b"; bad=1; }
else
    echo "FAIL asm: release build"; bad=1
fi
exit $bad
