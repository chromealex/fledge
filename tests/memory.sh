#!/bin/bash
# Memory safety and memory use of release builds (spec/memory.md):
# 1. every tests/ok file, every tests/memory program and every benchmark is built with `--release --emit-c`, the C
#    is compiled with -fsanitize=address,undefined (the runtime poisons what a release frees) and must print the
#    same as `fledge run`;
# 2. leak check of the plain release builds: `leaks --atExit` on macOS, LeakSanitizer in the ASan build on Linux;
# 3. the programs in tests/memory loop millions of times making garbage: their peak memory must stay below a bound.
# 4. a library whose calls end with a runtime error inside such loops keeps nothing of them.
# Usage: tests/memory.sh [path to fledge] [--quick | --short]
#   --quick: without the benchmarks; --short: only a fixed set of tests/ok, the files of tests/ok and tests/memory that
#   differ from origin/main, those of std modules that differ from it, and tests/memory as release builds
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
quick=0; short=0
case "$2" in --quick) quick=1 ;; --short) quick=1; short=1 ;; esac
# MinGW gcc has no AddressSanitizer, and clang's on Windows is for MSVC programs: Linux and macOS check this
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/memory.sh: no ASan for MinGW programs"; exit 0 ;; esac
export tmp=$(mktemp -d)
clean() { trap '' HUP; pkill -KILL -f "^$tmp/" 2> /dev/null; rm -rf "$tmp"; } # `leaks` leaves programs, see tests/objc.sh
trap clean EXIT
fail() { echo "FAIL $*"; touch "$tmp/failed"; }
. tests/lib/limit.sh
export limit_pl
secs=${MEMORY_LIMIT:-240} # for each program: one that hangs is named, with the stacks of its threads, before run.sh stops this script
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
    case $n in keep_* | links_* | split_loop | large_data | parallel_slots_loop | replaced | value_loop_region | value_return_region | memory | regressions | enums | maps | optional | thread_values | csv_test) return 0 ;; esac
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
    from=$SECONDS
    n=$(basename "$f" .fdg)
    [ "$(dirname "$f")" = "$tmp" ] || n=$(dirname "$f" | tr / _)_$n # bench/words and tests/ok/words.fdg run at the same time
    limit $secs "$fledge" run "$f" >"$tmp/$n.want" 2>&1 || { fail "run $f: $(head -c 300 "$tmp/$n.want")"; return; }
    limit $secs "$fledge" build --release "$f" -o "$tmp/$n" --emit-c "$tmp/$n.c" >"$tmp/$n.log" 2>&1 || { fail "build $f: $(head -c 300 "$tmp/$n.log")"; return; }
    limit $secs $cc -O1 -g $san -fwrapv -fno-math-errno -ffp-contract=off -w "$tmp/$n.c" -o "$tmp/$n.asan" $link -lm -pthread 2>"$tmp/$n.log" || { fail "cc $f: $(head -c 300 "$tmp/$n.log")"; return; }
    ASAN_OPTIONS=$leak_opt:abort_on_error=0 UBSAN_OPTIONS=print_stacktrace=1 limit $secs "$tmp/$n.asan" >"$tmp/$n.got" 2>"$tmp/$n.err" ||
        { fail "asan $f: exit $?, stderr: $(head -c 1500 "$tmp/$n.err")"; echo "  the end of its output: $(tail -c 600 "$tmp/$n.got")"; return; }
    cmp -s "$tmp/$n.want" "$tmp/$n.got" || fail "asan $f: output differs from run"
    if [ "$(uname -sm)" = "Darwin arm64" ] && command -v leaks >/dev/null; then # not on Intel Macs: see tests/objc.sh
        # leaks itself sometimes fails under load and gives no verdict: then once more (a real leak always has one)
        for _ in 1 2; do
            limit $secs leaks --atExit -- "$tmp/$n" >"$tmp/$n.leaks" 2>&1
            grep -q "leaks for" "$tmp/$n.leaks" && break
        done
        grep -q " 0 leaks for 0 total leaked bytes" "$tmp/$n.leaks" || { fail "leaks $f: $(grep -E 'leaks for' "$tmp/$n.leaks" | head -1), full output:"; head -60 "$tmp/$n.leaks"; }
    fi
    echo "$n: $((SECONDS - from)) s"
}
export -f one fail limit
export secs fledge cc san leak_opt link="${libs[*]}" # bash does not export arrays
printf '%s\n' "${files[@]}" | xargs -P "${MEMORY_JOBS:-4}" -I{} bash -c 'one "$1"' _ {} ||
    fail "not every program was checked with ASan: an xargs or bash of this script failed"

[ "$(uname)" = Darwin ] && ! command -v leaks >/dev/null && echo "SKIP memory leaks: no leaks (Xcode command line tools)"
[ "$(uname -sm)" = "Darwin x86_64" ] && echo "SKIP memory leaks: \`leaks\` leaves stopped programs on Intel Macs, and the CI machine froze around them (see tests/objc.sh)"
# peak memory in MB of a program
peak() {
    python3 -c '
import os, resource, subprocess, sys
p = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL)
_, _, r = os.wait4(p.pid, 0)
print(int(r.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)))' "$@"
}
# The checks of spec/memory.md ("the region is always that of the array or map") must stop a program where it is not so:
# the generated C with the choice of the region taken out or turned round, and each check alone.
cat > "$tmp/regions.fdg" <<'F'
fn rows() -> [{str: int}] {
	return [{}, {}]
}

// gives a text, so that its memory goes at the end of the task and not of the function
fn young() -> str {
	let old: {str: int} = {}
	var n = 0
	for r in 0..3 {
		// older than the loop in the first round, of the round itself in the others
		let a = match r {
			0 => old
			_ => rows()[0]
		}
		for i in 0..2 { a[str(i)] = i }
		n += len(a)
	}
	return str(n)
}

fn older() -> int {
	let by: {str: int} = {}
	var n = 0
	for r in 0..900 {
		let key = "item "+str(r)
		by[key+"!"] = r
		n += len(key)
	}
	return len(by)+n
}

fn main() {
	let t = spawn young()
	print(int(wait(t))+older())
}
F
"$fledge" build --release "$tmp/regions.fdg" -o "$tmp/regions" --emit-c "$tmp/regions.c" > /dev/null 2>&1 || fail "build regions.fdg"
region() { # wanted message or number, sed script for the C
    sed "$2" "$tmp/regions.c" > "$tmp/regions_x.c"
    [ -z "$2" ] || ! cmp -s "$tmp/regions.c" "$tmp/regions_x.c" || fail "regions: the change '$2' does not fit the C any more"
    $cc -O1 $san -fwrapv -w "$tmp/regions_x.c" -o "$tmp/regions_x" $link -lm -pthread 2> "$tmp/regions.log" || { fail "cc regions: $(head -c 300 "$tmp/regions.log")"; return; }
    got=$(ASAN_OPTIONS=detect_leaks=0:abort_on_error=0 "$tmp/regions_x" 2>&1)
    grep -qF "$1" <<< "$got" || fail "regions: wanted '$1' with '$2', got: $(head -c 300 <<< "$got")"
}
pick='s/\(if (m->n == m->cap) \)\{0,1\}a = tn_home(m, a);'; blind='s/define TN_RECORD(r) tn_record_check(r)/define TN_RECORD(r) ((void)(r))/'
region 7996 ""
region "fledge: after growth, the record" "$pick//"
region "fledge: at the end of a task, part or message, the record" "$pick//; $blind"
region "fledge: at a release, the record" "$pick/a = 0;/; $blind"

# Library calls on a host thread can end and start again.
$cc -O1 $san -w -Isrc -Ivendor tests/export/thread_memory.c -o "$tmp/thread_memory" $link -lm -pthread 2> "$tmp/thread_memory.log" || fail "cc thread_memory.c: $(head -c 300 "$tmp/thread_memory.log")"
ASAN_OPTIONS=$leak_opt "$tmp/thread_memory" || fail "thread_memory.c"

# the table by which keep loops find long texts (tn_text_put)
$cc -O1 $san -w -Isrc -Ivendor tests/memory_c/texts.c -o "$tmp/texts" $link -lm -pthread 2> "$tmp/texts.log" || fail "cc texts.c: $(head -c 300 "$tmp/texts.log")"
out=$(ASAN_OPTIONS=detect_leaks=0 "$tmp/texts" 2>&1); [ "$out" = "texts table: passed" ] || fail "texts.c: $(head -c 400 <<< "$out")"

# errors in copies for other threads: a value too deep (without sanitizers, which have stacks of their own), and no memory
$cc -O1 -w -Isrc -Ivendor tests/memory_c/copies.c -o "$tmp/copies" $link -lm -pthread 2> "$tmp/copies.log" || fail "cc copies.c: $(head -c 300 "$tmp/copies.log")"
out=$("$tmp/copies" deep 2>&1); st=$?; [ "$out" = "copies: passed" ] || fail "copies.c deep: exit $st $(head -c 400 <<< "$out")"
$cc -O1 $san -w -Isrc -Ivendor tests/memory_c/copies.c -o "$tmp/copies" $link -lm -pthread 2> "$tmp/copies.log" || fail "cc copies.c: $(head -c 300 "$tmp/copies.log")"
out=$(ASAN_OPTIONS=$leak_opt "$tmp/copies" memory 2>&1); [ "$out" = "copies: passed" ] || fail "copies.c memory: $(head -c 1200 <<< "$out")"

# glibc declares some functions only when asked, which macOS does not show: where zig is (the landing), build it for Linux
if [ "$(uname)" = Darwin ] && command -v zig > /dev/null; then
    for c in tests/memory_c/*.c; do
        zig cc -target x86_64-linux-gnu.2.34 -w -Isrc -Ivendor -c "$c" -o "$tmp/linux.o" 2> "$tmp/linux.log" || fail "$c for Linux: $(head -c 400 "$tmp/linux.log")"
    done
fi

# that table stays small in a loop that runs for ever and gives long texts to other threads, which free them
cat > "$tmp/endless.fdg" <<'F'
fn long_text(i: int) -> str {
	var s = "text "+str(i)+" "
	while len(s)<70000 { s += s }
	return s
}

fn eat(c: chan[str], done: chan[int]) {
	var n = 0
	for s in c { n += len(s)/70000 }
	send(done, n)
}

fn size(s: str) -> int { return len(s) }

fn main() {
	let rounds = int(args()[0])
	let c: chan[str] = channel(4)
	let done: chan[int] = channel(1)
	spawn eat(c, done)
	let m = mutex("")
	var kept = ["", "", "", ""]
	var n = 0
	for i in 0..rounds {
		let s = long_text(i)
		send(c, s)
		let t = spawn size(s)
		parallel {
			let a = long_text(i+1)
			let b = long_text(i+2)
		}
		lock m as x { x = a }
		kept[i%4] = str(i)
		if len(b)>0&&wait(t)==len(s) { n += 1 }
	}
	close(c)
	if let k = receive(done) { print(str(n+k-2*rounds)) }
}
F
"$fledge" build --release "$tmp/endless.fdg" -o "$tmp/endless" --emit-c "$tmp/endless.c" > /dev/null 2>&1 || fail "build endless.fdg"
sed 's/f_main(); return/f_main(); tn_flush(); printf("%lld\\n", (long long)tn_texts.cap); return/' "$tmp/endless.c" > "$tmp/endless_x.c"
$cc -O1 -fwrapv -w "$tmp/endless_x.c" -o "$tmp/endless_x" $link -lm -pthread 2> "$tmp/endless.log" || fail "cc endless: $(head -c 300 "$tmp/endless.log")"
for n in 100 400 1600; do out=$("$tmp/endless_x" $n 2>&1 | tr '\n' ' '); [ "$out" = "0 64 " ] || fail "endless, $n rounds: wanted 0 wrong and 64 slots, got $out"; done

# 4. a runtime error in a loop that frees: what the loop kept goes with the call, also large texts and arrays, and nested loops
mkdir -p "$tmp/loop_errors"
cat > "$tmp/loop_errors/er.fdg" <<'F'
struct Out {
	text: str
	parts: [str]
	nums: [int]
}

fn long(n: int) -> str {
	var s = "0123456789"
	while len(s)<n { s += s }
	return s[..n]
}

fn fill(o: Out, size, bad: int) {
	for i in 0..3 {
		o.nums = array(size, i)
		o.text = long(size)
		for k in 0..2 {
			o.text += str(k)
			o.parts[i%2+bad] = o.text
		}
	}
}

@export
fn step(size, bad: int) -> int {
	let o = Out { text: "", parts: ["", ""], nums: [] }
	var n = 0
	for i in 0..3 {
		fill(o, size, i==1 ? bad : 0)
		n += len(o.text)+len(o.nums)
	}
	return n
}
F
cat > "$tmp/loop_errors/host.c" <<'C'
#include <stdio.h>
#include <sys/resource.h>
#include "er.h"
static long peak(void) { // KB
    struct rusage r;
    getrusage(RUSAGE_SELF, &r);
#ifdef __APPLE__
    return r.ru_maxrss / 1024;
#else
    return r.ru_maxrss;
#endif
}
int main(void) {
    long early = 0, sum = 0;
    for (int i = 0; i < 600; i++) {
        if (i == 100) early = peak();
        sum += step(100 + i % 7 * 30000, i % 3 != 0);
    }
    printf("%ld\n", sum);
    if (peak() - early > 20000) printf("500 calls more, most with an error: %ld KB more\n", peak() - early);
    er_thread_end();
    return 0;
}
C
if "$fledge" build --release --lib static "$tmp/loop_errors/er.fdg" -o "$tmp/loop_errors/liber.a" > "$tmp/loop_errors/log" 2>&1 && (cd "$tmp/loop_errors" && $cc -O1 -w host.c liber.a -lm -lpthread $([ "$(uname)" = Linux ] && echo -ldl) -o host 2>> log); then
    out=$("$tmp/loop_errors/host" 2>&1)
    [ "$out" = 107941200 ] && echo "errors in loops: flat" || fail "errors in loops: $out"
else fail "errors in loops: $(tail -5 "$tmp/loop_errors/log")"; fi
# the same in a debug library, which keeps freed memory for FDG1031
if "$fledge" build --lib static --asan "$tmp/loop_errors/er.fdg" -o "$tmp/loop_errors/liber.a" > "$tmp/loop_errors/log" 2>&1 && (cd "$tmp/loop_errors" && sed -i.bak 's/i < 600/i < 30/' host.c && $cc -O1 -w -fsanitize=address host.c liber.a -lm -lpthread $([ "$(uname)" = Linux ] && echo -ldl) -o host 2>> log); then
    out=$("$tmp/loop_errors/host" 2> "$tmp/loop_errors/log" | head -1)
    [ "$out" = 5406060 ] || fail "errors in loops, debug library: $out $(grep -v FDG1001 "$tmp/loop_errors/log" | head -8)"
else fail "errors in loops, debug library: $(tail -5 "$tmp/loop_errors/log")"; fi

# programs that make hundreds of MB of garbage (1.3 GB for big_arrays) and keep little: the bound is 100 MB (the system allocator keeps some freed blocks)
flat() {
    n=$(basename "$1" .fdg)
    for mode in --release ""; do
        [ $short = 1 ] && [ -z "$mode" ] && continue
        out="$tmp/$n.flat${mode:+_release}"
        # `one` above has built it as a release already
        if [ -n "$mode" ] && [ -x "$tmp/tests_memory_$n" ]; then out="$tmp/tests_memory_$n"
        else "$fledge" build $mode "$1" -o "$out" >/dev/null 2>&1 || { fail "build $mode $1"; continue; }; fi
        # parallel_rounds: with every thread of the machine the allocator's caches alone vary between 55 and 110 MB. Two
        # threads need 65 to 75 MB, and 600 MB when the rounds are not freed
        mb=$([ "$n" = parallel_rounds ] && export FLEDGE_THREADS=2; peak "$out")
        echo "$n ${mode:-fast}: $mb MB"
        [ "$mb" -le 100 ] || fail "$1 ${mode:-fast}: peak memory $mb MB, more than 100 MB"
    done
}
export -f flat peak
export short
printf '%s\n' tests/memory/*.fdg | xargs -P "${MEMORY_JOBS:-4}" -I{} bash -c 'flat "$1"' _ {} ||
    fail "not every program of tests/memory was measured: an xargs or bash of this script failed"
[ -e "$tmp/failed" ] && exit 1
echo "memory tests passed"
