#!/bin/bash
# Memory safety and memory use of release builds (spec/memory.md):
# 1. every tests/ok file, every tests/memory program and every benchmark is built with `--release --emit-c`, the C
#    is compiled with -fsanitize=address,undefined (the runtime poisons what a release frees) and must print the
#    same as `fledge run`;
# 2. leak check of the plain release builds: `leaks --atExit` on macOS, LeakSanitizer in the ASan build on Linux;
# 3. the programs in tests/memory loop millions of times making garbage: their peak memory must stay below a bound.
# Usage: tests/memory.sh [path to fledge] [--quick | --short]
#   --quick: without the benchmarks; --short: only a fixed set of tests/ok, the files of tests/ok and tests/memory that
#   differ from origin/main, those of std modules that differ from it, and tests/memory as release builds
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
quick=0; short=0
case "$2" in --quick) quick=1 ;; --short) quick=1; short=1 ;; esac
# MinGW gcc has no AddressSanitizer, and clang's on Windows is for MSVC programs: Linux and macOS check this
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/memory.sh: no ASan for MinGW programs"; exit 0 ;; esac
export tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
fail() { echo "FAIL $*"; touch "$tmp/failed"; }
cc=${CC:-clang}
command -v "$cc" >/dev/null || cc=gcc
san="-fsanitize=address,undefined -fno-sanitize-recover=undefined -fno-omit-frame-pointer"
# gcc on Linux and clang everywhere support these; macOS has no LeakSanitizer on arm64
leak_opt=detect_leaks=0
[ "$(uname)" = Linux ] && leak_opt=detect_leaks=1

# vendored libraries of standard modules, as in the runtime library (build.rs)
libs=()
for c in std/lib/*.c; do
    [ -f "$c" ] || continue
    $cc -O1 -Ivendor -w -c "$c" -o "$tmp/lib_$(basename "$c" .c).o" || fail "cc $c"
    libs+=("$tmp/lib_$(basename "$c" .c).o")
done
[ "$(uname)" = Linux ] && libs+=(-ldl)

files=()
# is a file of tests/ok in the short set?
changed=$(git diff --name-only origin/main -- std tests src/runtime.c 2>/dev/null; git ls-files --others --exclude-standard tests 2>/dev/null)
in_short() {
    n=$(basename "$1" .fdg)
    case $n in keep_* | links_* | split_loop | replaced | value_loop_region | value_return_region | memory | regressions | enums | maps | optional | thread_values | csv_test) return 0 ;; esac
    grep -qxF "tests/ok/$n.fdg" <<< "$changed" || { [[ $n == std_* ]] && grep -qE "^std/${n#std_}\.(c|fdg)$" <<< "$changed"; }
}
for f in tests/ok/*.fdg; do
    [ $short = 1 ] && ! in_short "$f" && continue
    grep -q '^link \|extern fn' "$f" && continue # needs C files of its own; tests/ffi.sh covers it
    python3 tools/tests_to_main.py "$f" "$tmp/$(basename "$f")"
    files+=("$tmp/$(basename "$f")")
done
files+=(tests/memory/*.fdg)
# the benchmark programs that take no arguments: bench/NAME/NAME.fdg
if [ $quick = 0 ]; then
    for f in bench/*/*.fdg; do
        [ "$(basename "$(dirname "$f")")" = "$(basename "$f" .fdg)" ] && files+=("$f")
    done
fi

one() {
    f=$1
    n=$(basename "$f" .fdg)
    [ "$(dirname "$f")" = "$tmp" ] || n=$(dirname "$f" | tr / _)_$n # bench/words and tests/ok/words.fdg run at the same time
    "$fledge" run "$f" >"$tmp/$n.want" 2>&1 || { fail "run $f: $(head -c 300 "$tmp/$n.want")"; return; }
    "$fledge" build --release "$f" -o "$tmp/$n" --emit-c "$tmp/$n.c" >"$tmp/$n.log" 2>&1 || { fail "build $f: $(head -c 300 "$tmp/$n.log")"; return; }
    $cc -O1 -g $san -fwrapv -fno-math-errno -ffp-contract=off -w "$tmp/$n.c" -o "$tmp/$n.asan" $link -lm -pthread 2>"$tmp/$n.log" || { fail "cc $f: $(head -c 300 "$tmp/$n.log")"; return; }
    ASAN_OPTIONS=$leak_opt:abort_on_error=0 UBSAN_OPTIONS=print_stacktrace=1 "$tmp/$n.asan" >"$tmp/$n.got" 2>"$tmp/$n.err" ||
        { fail "asan $f: exit $?, stderr: $(head -c 1500 "$tmp/$n.err")"; echo "  the end of its output: $(tail -c 600 "$tmp/$n.got")"; return; }
    cmp -s "$tmp/$n.want" "$tmp/$n.got" || fail "asan $f: output differs from run"
    if [ "$(uname)" = Darwin ] && command -v leaks >/dev/null; then
        # leaks itself sometimes fails under load and gives no verdict: then once more (a real leak always has one)
        for _ in 1 2; do
            leaks --atExit -- "$tmp/$n" >"$tmp/$n.leaks" 2>&1
            grep -q "leaks for" "$tmp/$n.leaks" && break
        done
        grep -q " 0 leaks for 0 total leaked bytes" "$tmp/$n.leaks" || { fail "leaks $f: $(grep -E 'leaks for' "$tmp/$n.leaks" | head -1), full output:"; head -60 "$tmp/$n.leaks"; }
    fi
}
export -f one fail
export fledge cc san leak_opt link="${libs[*]}" # bash does not export arrays
printf '%s\n' "${files[@]}" | xargs -P "${MEMORY_JOBS:-4}" -I{} bash -c 'one "$1"' _ {}

[ "$(uname)" = Darwin ] && ! command -v leaks >/dev/null && echo "SKIP memory leaks: no leaks (Xcode command line tools)"
# peak memory in MB of a program
peak() {
    python3 - "$@" <<'EOF'
import os, resource, subprocess, sys
p = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL)
_, _, r = os.wait4(p.pid, 0)
print(int(r.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)))
EOF
}
# programs that make hundreds of MB of garbage (1.3 GB for big_arrays) and keep little: the bound is 100 MB (the system allocator keeps some freed blocks)
for f in tests/memory/*.fdg; do
    n=$(basename "$f" .fdg)
    for mode in --release ""; do
        [ $short = 1 ] && [ -z "$mode" ] && continue
        "$fledge" build $mode "$f" -o "$tmp/$n.flat" >/dev/null 2>&1 || { fail "build $mode $f"; continue; }
        # parallel_rounds: with every thread of the machine the allocator's caches alone vary between 55 and 110 MB. Two
        # threads need 65 to 75 MB, and 600 MB when the rounds are not freed
        mb=$([ "$n" = parallel_rounds ] && export FLEDGE_THREADS=2; peak "$tmp/$n.flat")
        echo "$n ${mode:-fast}: $mb MB"
        [ "$mb" -le 100 ] || fail "$f ${mode:-fast}: peak memory $mb MB, more than 100 MB"
    done
done
[ -e "$tmp/failed" ] && exit 1
echo "memory tests passed"
