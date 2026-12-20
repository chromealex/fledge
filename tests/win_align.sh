#!/bin/bash
# Windows: no instruction that needs 32- or 64-byte alignment moves a vector to or from memory. gcc on Win64 aligns the
# stack to 16 bytes only (gcc bug 54412), so such a move crashes by chance; UNALIGNED in src/lib.rs and build.rs turn
# them into unaligned ones. Looks at the machine code of the runtime library and of built programs.
# Usage: tests/win_align.sh [path to fledge]
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) ;; *) echo "SKIP tests/win_align.sh: for MinGW gcc on Windows"; exit 0 ;; esac
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL win_align $*"; bad=1; }
code() { objdump -d --no-show-raw-insn "$1" > "$dir/code" && grep -q ymm "$dir/code"; } # false without AVX code
aligned() { grep -E 'vmov(ap[sd]|dqa[0-9]*) .*%[yz]mm' "$dir/code" | grep '('; }

# ARM64 does not have AVX. Exercise the same vector program in each build
# mode and check that all executable images are native, including fledge.
if gcc -dumpmachine | grep -q '^aarch64-'; then
    [ -f "$fledge.exe" ] && fledge=$fledge.exe
    python3 tools/windows_pe.py ARM64 "$fledge" || fail "compiler architecture"
    python3 tools/tests_to_main.py tests/ok/std_encoding.fdg "$dir/p.fdg" || exit 1
    for mode in "" -g --release; do
        "$fledge" build $mode "$dir/p.fdg" -o "$dir/p.exe" > "$dir/log" 2>&1 || { fail "build $mode: $(head -c 300 "$dir/log")"; continue; }
        python3 tools/windows_pe.py ARM64 "$dir/p.exe" || fail "build $mode architecture"
        "$dir/p.exe" || fail "run $mode"
    done
    exit $bad
fi

# the search finds them where the flag is missing
cat > "$dir/c.c" <<'C'
#include <immintrin.h>
__attribute__((target("avx2"))) void f(const char *a, char *b) {
    __m256i x = _mm256_loadu_si256((const __m256i *)a), y = _mm256_add_epi8(x, x);
    _mm256_storeu_si256((__m256i *)b, y);
}
C
gcc -O0 -c "$dir/c.c" -o "$dir/c.o" && code "$dir/c.o" && [ -n "$(aligned)" ] || fail "the control has none: the search is wrong"

lib=$(find "$(dirname "$fledge")/build" -name libfledgert.a 2> /dev/null -exec ls -t {} + | head -1) # the newest: a cache may keep older ones
if [ -z "$lib" ] && [ -f "$(dirname "$fledge")/libfledge.a" ]; then # no build folder: the runtime as it lies in the library for C hosts
    (cd "$dir" && ar x "$(dirname "$fledge")/libfledge.a" $(ar t "$(dirname "$fledge")/libfledge.a" | grep -E -- '-(runtime|regex|json|encoding|crypto|image|inflate|jpeg)\.o$') && ar rc rt.a ./*-*.o) && lib=$dir/rt.a
fi
if [ -n "$lib" ] && code "$lib"; then
    [ -z "$(aligned)" ] || fail "$lib: $(aligned | wc -l) aligned moves, first: $(aligned | head -1)"
else
    fail "no libfledgert.a with AVX code in the build folder next to $fledge"
fi
python3 tools/tests_to_main.py tests/ok/std_encoding.fdg "$dir/p.fdg"
for mode in -g --release; do
    "$fledge" build $mode "$dir/p.fdg" -o "$dir/p.exe" > "$dir/log" 2>&1 || { fail "build $mode: $(head -c 300 "$dir/log")"; continue; }
    code "$dir/p.exe" || { fail "no AVX code in the program of build $mode"; continue; }
    [ -z "$(aligned)" ] || fail "build $mode: $(aligned | wc -l) aligned moves, first: $(aligned | head -1)"
done
exit $bad
