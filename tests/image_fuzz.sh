#!/bin/bash
# Fuzzes the PNG and JPEG readers of `image` (tests/fuzz/image_read.c) under ASan and UBSan.
# Usage: tests/image_fuzz.sh [fledge, unused]; FUZZ_SECONDS=600 FUZZ_JOBS=4 for a long run (default 10 s, 1 job).
# Damaged JPEG files may differ in a few pixels between ARM64, x86-64 and wasm32: stb's transform treats numbers out of
# range differently in its versions for NEON, SSE2 and plain C. Whole files, and the numbers before the transform, are equal.
# IMAGE_PLANT=1 also checks that the fuzzer finds out-of-bounds accesses put into copies of the readers.
# IMAGE_CC=/path/to/clang (one with libFuzzer) IMAGE_CORPUS=DIR: coverage-guided, DIR keeps what it finds.
here=$(realpath "$(dirname "$0")")
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*) echo "note: tests/image_fuzz.sh needs ASan, UBSan and zlib's header; skipped on Windows"; exit 0 ;;
esac
cc=${IMAGE_CC:-$(command -v clang || command -v cc)}
echo '#include <zlib.h>' | "$cc" -fsyntax-only -x c - 2>/dev/null || { echo "note: no zlib.h, tests/image_fuzz.sh skipped"; exit 0; }
kind=-DFUZZ_MAIN san=address,undefined sdk=
[ -n "$IMAGE_CC" ] && { kind= san=fuzzer,$san; [ "$(uname -s)" = Darwin ] && sdk="-isysroot $(xcrun --show-sdk-path)"; }
# stb_image.h adds 0 to a null pointer when the first IDAT chunk of a file only it reads is empty: harmless, vendored
printf '[pointer-overflow]\nsrc:*/vendor/stb/stb_image.h\n' > "$dir/ignore"
ignore=-fsanitize-ignorelist=$dir/ignore
echo | "$cc" -fsanitize=undefined "$ignore" -fsyntax-only -x c - 2>/dev/null || ignore=-fno-sanitize=pointer-overflow
# build OUT [FILE OLD NEW]: the fuzzer, with OLD replaced by NEW in one of the sources
build() {
    rm -rf "$dir/src"; mkdir "$dir/src"
    cp "$here"/../std/lib/{stb,png,jpeg}.c "$here/../std/image.c" "$dir/src"
    if [ $# = 4 ]; then
        python3 - "$dir/src/$2" "$3" "$4" <<'PY' || { echo "FAIL the place for a planted error is gone: $3"; exit 1; }
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
sys.exit(1) if s.count(a) != 1 else open(p, 'w').write(s.replace(a, b))
PY
    fi
    "$cc" $sdk -g -O1 -fsanitize=$san -fno-sanitize-recover=all "$ignore" $kind -w -I"$here/../vendor" -I"$dir/src" '-DIMAGE_SRC(f)=<f>' \
        "$here/fuzz/image_read.c" -o "$1" -lz -lm -ldl || { echo "FAIL cannot build the fuzzer"; exit 1; }
}
# run PROGRAM SECONDS SEED
run() {
    if [ -n "$IMAGE_CC" ]; then
        "$1" -max_total_time="$2" -seed="$3" -max_len=6000 -rss_limit_mb=4096 -print_final_stats=1 -artifact_prefix="${IMAGE_CORPUS:-$dir}/crash-" ${IMAGE_CORPUS:+"$IMAGE_CORPUS"}
    else "$1" "$2" "$3"; fi
}
# stb asks for a size below 0 for some headers of PNG files; malloc refuses it and stb reports "out of memory"
export ASAN_OPTIONS=allocator_may_return_null=1${ASAN_OPTIONS:+:$ASAN_OPTIONS}
bad=0
if [ -n "$IMAGE_PLANT" ]; then
    plant() {
        build "$dir/plant" "$1" "$2" "$3"
        if run "$dir/plant" 60 7 > "$dir/log" 2>&1; then echo "FAIL not found: $3"; bad=1
        else echo "found: $(grep 'SUMMARY\|runtime error\|^FAIL' "$dir/log" | head -1 | sed "s|$dir/||g" | cut -c1-120)"; fi
    }
    plant stb.c 'b->end - b->p >= 8 &&' 'b->end - b->p >= 7 &&'
    plant stb.c 'if (b->p == b->end) {' 'if (b->p > b->end) {'
    plant stb.c 'if (b->n <= 56) fdg_jpeg_fill_slow(b);  // the end may' '// the end may'
    plant stb.c 'for (int c = first; c < end; c++)' 'for (int c = first; c <= end; c++)'
    plant stb.c $'} while (k < 64);\n    b->bits' $'} while (k < 80);\n    b->bits'
    plant png.c 'calloc(row + 2, 1)' 'calloc(row + 1, 1)'
    plant png.c $'            while (y < h) {\n                z.next_out' $'            while (y <= h) {\n                z.next_out'
fi
build "$dir/fuzz"
pids=
for j in $(seq "${FUZZ_JOBS:-1}"); do
    run "$dir/fuzz" "${FUZZ_SECONDS:-10}" $((j * 7919 + ${FUZZ_SEED:-$RANDOM})) > "$dir/out$j" 2>&1 &
    pids="$pids $!"
done
j=0
for p in $pids; do
    j=$((j + 1))
    if wait $p; then grep '^fuzz image:\|^Done\|cov:.*DONE\|DONE.*cov:' "$dir/out$j"; else echo "FAIL fuzz job $j:"; grep -v '^#' "$dir/out$j" | tail -60; bad=1; fi
done
exit $bad
