#!/bin/bash
# Hand-written vector code against plain versions written in Fledge (tests/asm/README.md):
# 1. every function of std/, src/ and the vendored C they include that has assembly, intrinsics or vector types is
#    in tests/asm/refs.txt with its plain version (tests/asm/scan.py), and the scan still finds new ones;
# 2. both give the same on edge cases and random input (tests/asm/diff.fdg), on an ARM Mac also as x86-64 code.
# Usage: tests/asm_ref.sh [path to fledge] [SECONDS [SEED]]     SECONDS: fuzz that long with new random input
here=$(realpath "$(dirname "$0")")
root=${ASM_ROOT:-$here/..} # the checkout whose C is tested
fledge=$(realpath "${1:-$here/../target/release/fledge}")
seconds=${2:-0}
seed=${3:-1}
[ "$seconds" = 0 ] || seed=${3:-$RANDOM}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL asm_ref $*"; bad=1; }

python3 "$here/asm/scan.py" "$root" || bad=1
# the scan sees each kind of vector code
mkdir -p "$dir/new/std/lib" "$dir/new/src"
cp "$root/src/runtime.c" "$root/src/vm.c" "$dir/new/src/"
cp "$root/std/encoding.c" "$dir/new/std/"
n=0
while IFS= read -r line; do
    n=$((n + 1))
    printf 'int a(void);\nstatic int new_code(int x)\n{\n    %s\n    return x;\n}\n' "$line" > "$dir/new/std/lib/new.c"
    python3 "$here/asm/scan.py" "$dir/new" > "$dir/log" && fail "scan.py misses: $line"
    grep -q 'std/lib/new.c:4: new_code has' "$dir/log" || fail "scan.py reports for '$line': $(cat "$dir/log")"
done <<'C'
__asm__ volatile("nop");
asm("nop");
__m128i v = _mm_setzero_si128();
x = (int)_mm_crc32_u8(x, 1);
uint8x16_t v = vdupq_n_u8(1);
x = vaddvq_u8(p);
x = __crc32b(x, 1);
int q __attribute__((vector_size(16))) = {x};
x = __builtin_ia32_crc32qi(x, 1);
C
[ $n = 9 ] || fail "scan cases: $n"
printf 'static uint8x8_t f(uint8x8_t a)\n{\n    return a;\n}\n' > "$dir/new/std/lib/new.c"
python3 "$here/asm/scan.py" "$dir/new" > "$dir/log" && fail "scan.py misses a function that takes vectors"
grep -q 'new.c:1: f has' "$dir/log" || fail "scan.py names a function that takes vectors: $(cat "$dir/log")"
printf '// _mm_add_epi32(a, b)\nint f(int x) { return x; /* vld1q_u8 */ }\nconst char *s = "asm(1) _mm_add_epi8";\n' > "$dir/new/std/lib/new.c"
python3 "$here/asm/scan.py" "$dir/new" || fail "scan.py reports a comment or a string"

mkdir "$dir/t"
cp "$here/asm/shim.c" "$here/asm/ref.fdg" "$here/asm/diff.fdg" "$dir/t/"
python3 "$here/asm/parts.py" "$root" "$dir/t" || fail "parts.py"
cd "$dir/t" || exit 1
"$fledge" build --release diff.fdg -o diff --emit-c diff.c > log 2>&1 || { fail "build: $(head -c 800 log)"; exit 1; }
./diff "$seed" "$seconds" || fail "seed $seed"
if [ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ] && arch -x86_64 /usr/bin/true 2>/dev/null; then
    # SSE2 and AVX2 under Rosetta, which runs AVX2 but hides it from CPUID; it has no SHA-NI (CI tests that)
    # in the kept C the runtime's functions are static: the shim reaches the two it calls under other names
    printf '\nchar *shim_room(int64_t n) { return tn_module_room(n); }\nvoid shim_room_end(char *p, int64_t k) { tn_module_room_end(p, k); }\n' >> diff.c
    x86="clang -arch x86_64 -O2 -fwrapv -fno-math-errno -ffp-contract=off -w"
    if $x86 -Dtn_module_room=shim_room -Dtn_module_room_end=shim_room_end -c shim.c -o shim_x86.o 2> log &&
        $x86 shim_x86.o diff.c -o diff_x86 -lm 2> log; then
        ASM_LEVEL=2 arch -x86_64 ./diff_x86 "$seed" "$seconds" || fail "x86-64, seed $seed"
    else
        fail "x86-64 build: $(head -c 800 log)"
    fi
elif [ "$(uname -s)-$(uname -m)" = Darwin-arm64 ]; then
    echo "SKIP asm_ref x86-64: no Rosetta"
fi
exit $bad
