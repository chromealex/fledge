#!/bin/bash
# Tests of spec/concurrency.md beyond tests/run.sh: the thread tests of tests/ok with 1, 2, 8 and 128 threads in every mode
# and again and again (an order of threads that fails shows up sooner or later), the same C with every malloc
# filled with digits (memory read before it is written), many types sent between threads
# (tests/threads_desc.py), which values stay on their thread (tests/threads_ptr.py), what parts may store in
# items (tests/threads_items.py) and not through other values (tests/threads_holders.py), who
# else may have an array of slots (tests/threads_slots.py), the errors of
# tests/threads/check and tests/threads/runtime, and with --tsan ThreadSanitizer on the C of each.
# Usage: tests/threads.sh [path to fledge] [--tsan]
#        tests/threads.sh PATH --stress N: repeat channel and ring tests N times
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")" && pwd)
export FLEDGE_SELF_CHECK=1 # the compiler stops when its two views of what parts store differ (src/conc.rs, `both`)
tsan=0; [ "$2" = --tsan ] && tsan=1
[ $tsan = 1 ] || echo "SKIP ThreadSanitizer: only with --tsan"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
. "$here/lib/limit.sh"

if [ "$2" = --stress ]; then
    for f in "$here"/ok/{channel_stress,rings}.fdg; do
        python3 "$here/../tools/tests_to_main.py" "$f" "$dir/all.fdg" || { fail "prepare $f"; continue; }
        "$fledge" build --release "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1 || { fail "build $f: $(head -c 600 "$dir/log")"; continue; }
        for on in "" 0,1 0; do
            [ -n "$on" ] && { command -v taskset >/dev/null || continue; }
            start=$(date +%s)
            n=${3:-20}; [ "$on" = 0 ] && case "$f" in *rings*) n=3 ;; esac # a full or empty ring spins: slow on one core
            for i in $(seq "$n"); do
                limit 120 ${on:+taskset -c $on} "$dir/all" >"$dir/out" 2>&1 || { fail "stress $(basename "$f") cores=${on:-all} run $i: exit $? $(tail -5 "$dir/out")"; break; }
            done
            echo "$(basename "$f") cores=${on:-all}: $i runs, $(($(date +%s) - start)) s"
        done
    done
    exit $bad
fi

fill=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) ;; *) command -v clang >/dev/null && fill=1 ;; esac
[ -n "$fill" ] || echo "SKIP threads with filled malloc: no clang, or Windows"
cat >"$dir/fill.h" <<'END'
#define _GNU_SOURCE
#include <stdlib.h>
#include <string.h>
static void *fill_malloc(size_t n) { void *p = (malloc)(n); if (p) memset(p, '7', n); return p; }
#define malloc(n) fill_malloc(n)
END

for f in "$here"/ok/{parallel,parallel_items,parallel_items_nested,parallel_rows,tasks,task_cancel,task_ends,handle_ends,memory_model,channels,channel_bursts,channel_integers,shared,shared_names,items_in_place,thread_values,shared_data,rings,job_graphs,job_aliases,job_structs,function_values,function_values_cycles,channel_stress,random_threads}.fdg "$here"/memory/parallel_rounds.fdg "$here"/memory/job_struct_rounds.fdg; do
    grep -q '^test ' "$f" && for n in 1 2 8 128; do # `fledge test` refuses a program without tests (FDG0031)
        for mode in "" --interpret; do
            out=$(FLEDGE_THREADS=$n limit 120 "$fledge" test $mode "$f") || fail "test $mode $f ($n threads): $(echo "$out" | head -c 600)"
        done
    done
    python3 "$here/../tools/tests_to_main.py" "$f" "$dir/all.fdg"
    for mode in "" --release; do
        "$fledge" build $mode "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1 || { fail "build $mode $f: $(head -c 600 "$dir/log")"; continue; }
        for n in "" "" "" 1 2 8 128; do # "" is a thread for each core
            limit 120 env ${n:+FLEDGE_THREADS=$n} "$dir/all" >"$dir/out" 2>&1 || { fail "run $mode $f (${n:-default} threads): $(tail -5 "$dir/out")"; break; }
        done
    done
    # every malloc filled with '7': macOS gives zeroed memory, which hides reads of memory nobody wrote
    if [ -n "$fill" ]; then
        "$fledge" build --release --emit-c "$dir/all.c" "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
        cat "$dir/fill.h" "$dir/all.c" >"$dir/filled.c" && clang -O1 -w "$dir/filled.c" -o "$dir/filled" -lm -lpthread >"$dir/log" 2>&1 ||
            { fail "filled malloc build $f: $(head -c 600 "$dir/log")"; continue; }
        limit 120 "$dir/filled" >"$dir/out" 2>&1 || fail "filled malloc $f: $(tail -5 "$dir/out")"
    fi
    if [ $tsan = 1 ]; then
        # ThreadSanitizer on the generated C: no report may appear
        "$fledge" build --release --emit-c "$dir/all.c" "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
        clang -O1 -g -fsanitize=thread -w "$dir/all.c" -o "$dir/tsan" -lm -lpthread >"$dir/log" 2>&1 ||
            { fail "tsan build $f: $(head -c 600 "$dir/log")"; continue; }
        TSAN_OPTIONS=halt_on_error=1 limit 300 "$dir/tsan" >"$dir/out" 2>&1 || fail "tsan $f: $(grep -m3 -A12 WARNING "$dir/out" | head -40)"
    fi
done

# what parts store in items, with 1, 2 and 28 threads in each mode (above, built programs use all cores)
for t in parallel_items parallel_items_nested; do
    python3 "$here/../tools/tests_to_main.py" "$here/ok/$t.fdg" "$dir/all.fdg"
    "$fledge" build "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1 && "$fledge" build --release "$dir/all.fdg" -o "$dir/rel" >"$dir/log" 2>&1 || fail "build $t: $(head -c 600 "$dir/log")"
    for n in 1 2 28; do
        for c in "$fledge run $dir/all.fdg" "$fledge run --interpret $dir/all.fdg" "$dir/all" "$dir/rel"; do
            FLEDGE_THREADS=$n limit 120 $c >"$dir/out" 2>&1 || fail "$t, $n threads, ${c#"$dir"/}: $(tail -c 300 "$dir/out")"
        done
    done
done

# handlers in an array that call each other: the check follows each once and not along every way (that takes years)
python3 - >"$dir/handlers.fdg" <<'END'
print("struct Route {\n\trun: fn(int) -> int\n}\n\nfn go(rs: [Route], i: int, n: int) -> int {\n\tif n<=0 { return i }")
print("\tlet f = rs[i%len(rs)].run\n\treturn f(n-1)\n}\n\nfn main() {\n\tlet rs: [Route] = []")
for i in range(400): print(f"\tpush(rs, Route {{ run: n => go(rs, {i+1}, n) }})")
print("\tlet f: fn() -> int = () => go(rs, 0, 20)\n\tassert wait(spawn f())==go(rs, 0, 20)\n}")
END
limit 120 "$fledge" run "$dir/handlers.fdg" >"$dir/out" 2>&1 || fail "400 handlers that call each other: $(head -c 400 "$dir/out")"

# the first search for a text in a program, by several threads at once: what the processor can is found out then
if [ $tsan = 1 ]; then
    cat >"$dir/search.fdg" <<'END'
fn main() {
	let found = array(64, 0)
	let words = ["some text with a needle in it", "nothing here", "needle", "a longer text that has the needle at its end"]
	parallel for i in 0..64 { found[i] = find(words[i%4], "needle") }
	for i in 0..64 { assert found[i]==[17, -1, 0, 27][i%4] }
}
END
    "$fledge" build --release --emit-c "$dir/all.c" "$dir/search.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
    clang -O1 -g -fsanitize=thread -w "$dir/all.c" -o "$dir/tsan" -lm -lpthread >"$dir/log" 2>&1 || fail "tsan build of search: $(head -c 600 "$dir/log")"
    for i in 1 2 3 4 5; do TSAN_OPTIONS=halt_on_error=1 limit 120 "$dir/tsan" >"$dir/out" 2>&1 || { fail "tsan search: $(grep -m3 -A12 WARNING "$dir/out" | head -40)"; break; }; done
    # the first `parallel` of a program, by several tasks at once: the number of threads is found out then
    cat >"$dir/first.fdg" <<'END'
fn part(k: int) -> long {
	let a = array(100, 0)
	parallel for i in 0..100 { a[i] = i*k }
	return sum(a)
}

fn main() {
	let ts = map(range(0, 8), k => spawn part(k))
	for k in 0..8 { assert wait(ts[k])==4950*k }
}
END
    "$fledge" build --release --emit-c "$dir/all.c" "$dir/first.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
    clang -O1 -g -fsanitize=thread -w "$dir/all.c" -o "$dir/tsan" -lm -lpthread >"$dir/log" 2>&1 || fail "tsan build of first: $(head -c 600 "$dir/log")"
    for i in 1 2 3 4 5; do TSAN_OPTIONS=halt_on_error=1 limit 120 "$dir/tsan" >"$dir/out" 2>&1 || { fail "tsan first parallel: $(grep -m3 -A12 WARNING "$dir/out" | head -40)"; break; }; done
    # the first use of a module by several threads at once: what it finds out then, it keeps for all
    first_use() { # name, flags of the linker, use lines, expression of i that is a text
        printf '%b\n\nfn main() {\n\tlet out = array(64, "")\n\tparallel for i in 0..64 { out[i] = %s }\n\tassert len(unique(out))==1\n}\n' "$3" "$4" >"$dir/use.fdg"
        "$fledge" build --release --emit-c "$dir/all.c" "$dir/use.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
        clang -O1 -g -fsanitize=thread -w "$dir/all.c" -o "$dir/tsan" -lm -lpthread $2 >"$dir/log" 2>&1 || { fail "tsan build of $1: $(head -c 600 "$dir/log")"; return; }
        for i in 1 2 3 4 5 6 7 8; do TSAN_OPTIONS=halt_on_error=1 limit 120 "$dir/tsan" >"$dir/out" 2>&1 || { fail "tsan first use of $1: $(grep -m3 -A12 WARNING "$dir/out" | head -40)"; break; }; done
    }
    first_use terminal "" "use terminal" 'terminal.color("text", "red")'
    sodium=$(pkg-config --libs libsodium 2>/dev/null || { [ -d /opt/homebrew/opt/libsodium ] && echo "-L/opt/homebrew/lib -lsodium"; })
    if [ -n "$sodium" ]; then first_use crypto "$sodium" "use crypto" 'crypto.sha256("text")'; else echo "SKIP first use of crypto: no libsodium"; fi
    if [ "$(uname -s)" = Darwin ]; then first_use objc "-lobjc -framework Foundation" "use objc\\n\\nfn known(name: str) -> str {\\n\\tlet s = objc.sel(name)\\n\\treturn name\\n}" 'known("length"+str(i%1))'; fi
fi

for t in threads_ptr threads_share threads_holders threads_items threads_slots; do
    out=$(python3 "$here/$t.py" "$fledge") || fail "$t: $(echo "$out" | head -20 | cut -c1-400)"
done

# the first parallel loop of a program, one whose items have a known cost: its helpers start although none were there
# (a loop of over 2 ms once stayed on one thread: 29 Dec 2026, bench/pipeline)
case "$(uname -s)" in
    Darwin) threads_of() { ps -M -p "$1" | tail -n +2 | wc -l; } ;;
    Linux) threads_of() { ls "/proc/$1/task" | wc -l; } ;;
    *) threads_of() { echo skip; } ;;
esac
if [ "$(threads_of $$)" = skip ]; then echo "SKIP helpers of the first parallel loop: threads are counted on macOS and Linux only"; else
    cat >"$dir/known.fdg" <<'END'
use time
fn main() {
	let xs = array(20000000, 7)
	var total: long = 0
	for r in 1..3 { total += sum(map(filter(xs, x => x>r), x => x*r%1000)) }
	print(total)
	time.sleep(20000)
}
END
    "$fledge" build --release "$dir/known.fdg" -o "$dir/known" >"$dir/log" 2>&1 || fail "build known: $(head -c 600 "$dir/log")"
    FLEDGE_THREADS=4 "$dir/known" >"$dir/out" 2>&1 & p=$!
    for i in $(seq 100); do n=$(threads_of $p); [ "$n" -ge 4 ] && break; sleep 0.1; done
    [ "$n" -ge 4 ] || fail "the first parallel loop, of a known cost, ran on $n thread(s) instead of 4"
    kill $p; wait $p 2>/dev/null
fi

# types of many shapes between threads, in the modes that read the layout texts from the data of the program
python3 "$here/threads_desc.py" "$dir/desc.fdg"
for mode in run "run --interpret"; do
    limit 120 "$fledge" $mode "$dir/desc.fdg" >"$dir/out" 2>&1 || fail "threads_desc $mode: $(tail -1 "$dir/out" | head -c 300)"
done
for mode in "" --release; do
    "$fledge" build $mode "$dir/desc.fdg" -o "$dir/desc" >"$dir/log" 2>&1 || { fail "threads_desc build $mode: $(head -c 300 "$dir/log")"; continue; }
    limit 120 "$dir/desc" >"$dir/out" 2>&1 || fail "threads_desc build $mode: $(tail -1 "$dir/out" | head -c 300)"
done

# an error from another thread says where its part, job or task began: the line in its file, and that file by name
mkdir "$dir/files"
printf '// a file before the others\nfn small(n: int) -> int {\n\tassert n<5\n\treturn n\n}\n' >"$dir/files/lib.fdg"
cat >"$dir/files/work.fdg" <<'END'
use lib
fn block() {
	parallel {
		let a = lib.small(1)
		let b = lib.small(7)
	}
}
fn jobs() {
	let g = graph()
	job(g, () => lib.small(1))
	job(g, () => lib.small(8))
	run(g)
}
fn task() { print(wait(spawn lib.small(9))) }
fn stuck() {
	let ch: chan[int] = channel(1)
	receive(ch)
}
END
cat >"$dir/files/main.fdg" <<'END'
use lib
use work
fn main() {
	let k = trim(read_input())
	if k=="block" { work.block() }
	if k=="jobs" { work.jobs() }
	if k=="task" { work.task() }
	if k=="stuck" { work.stuck() }
	if k=="here" { wait(spawn lib.small(9)) }
}
END
cd "$dir/files" || exit 1
"$fledge" build main.fdg -o "$dir/fast" >"$dir/log" 2>&1 && "$fledge" build --release main.fdg -o "$dir/rel" >"$dir/log" 2>&1 || fail "build of files: $(head -c 600 "$dir/log")"
while IFS='|' read -r k want; do
    for c in "$fledge run main.fdg" "$fledge run --interpret main.fdg" "$dir/fast" "$dir/rel"; do
        limit 120 $c <<<"$k" >"$dir/out" 2>&1
        grep -qF -- "$want" "$dir/out" || fail "place of an error in $k, ${c#"$dir"/}: want $want, got $(head -c 400 "$dir/out")"
    done
done <<'END'
block|assertion failed (in line 5 of work.fdg, the first line of `parallel` that failed)","file":"lib.fdg","at":"3"
jobs|assertion failed (in the job of line 11 of work.fdg, the first job that failed)","file":"lib.fdg","at":"3"
task|assertion failed (in the task of `spawn` at line 14 of work.fdg)","file":"lib.fdg","at":"3"
stuck|main waits in receive at line 17 of work.fdg","file":"work.fdg","at":"17"
here|assertion failed (in the task of `spawn` at line 9)","file":"lib.fdg","at":"3"
END
# the text has no full path, "file" has the one of the command as before
cd "$here/.." || exit 1
limit 120 "$fledge" run "$dir/files/main.fdg" <<<block >"$dir/out" 2>&1
grep -qF -- '(in line 5 of work.fdg, the first' "$dir/out" && grep -qF -- 'files/lib.fdg","at":"3"' "$dir/out" || fail "place of an error, full path: $(head -c 400 "$dir/out")"

# check/: the first line says `// expect CODE ["text"] [fix]`; `// after: LINE` is a line that `fledge fix` writes
cp -R "$here/threads/check/lib" "$dir/" # modules that some of them use
for f in "$here"/threads/check/*.fdg; do
    [ -f "$f" ] || continue # a file that moved while the loop ran
    head=$(head -1 "$f" </dev/null)
    code=$(echo "$head" | awk '{print $3}')
    text=$(echo "$head" | sed -n 's/.*"\(.*\)".*/\1/p')
    cp "$f" "$dir/a.fdg"
    "$fledge" check "$dir/a.fdg" >"$dir/out" && { fail "accepted: $f"; continue; }
    grep -q "\"code\":\"$code\"" "$dir/out" || { fail "$f: want $code, got $(head -c 400 "$dir/out")"; continue; }
    [ -z "$text" ] || grep -qF -- "$text" "$dir/out" || fail "$f: message without \"$text\": $(head -c 400 "$dir/out")"
    if echo "$head" | grep -q ' only$'; then # one error, not a second one that follows from it
        [ "$(grep -o '"code":' "$dir/out" | wc -l)" -eq 1 ] || fail "$f: more than one error: $(head -c 400 "$dir/out")"
    fi
    if echo "$head" | grep -q ' fix$'; then
        grep -q '"fix"' "$dir/out" || fail "$f: no fix"
        after=$(sed -n 's,^// after: ,,p' "$f")
        "$fledge" fix "$dir/a.fdg" >/dev/null 2>&1
        [ -z "$after" ] || grep -qF -- "$after" "$dir/a.fdg" || fail "$f: fix did not write: $after"
    fi
done

# (60 s: a busy Mac needs seconds to start a program for the first time)
# runtime/: `// expect CODE ["text"]` is the runtime error (exit 101), `// expect exit N` an exit code. A text
# `line N` is also found as the place of the error, "at":"N".
for f in "$here"/threads/runtime/*.fdg; do
    [ -f "$f" ] || continue # a file that moved while the loop ran
    head=$(head -1 "$f" </dev/null)
    code=$(echo "$head" | awk '{print $3}')
    text=$(echo "$head" | sed -n 's/.*"\(.*\)".*/\1/p')
    alt=$(echo "$text" | sed -n 's/^line \([0-9]*\)$/"at":"\1"}/p')
    for mode in run interpret build; do
        case $mode in
            run) limit 120 "$fledge" run "$f" >"$dir/out" 2>&1; st=$? ;;
            interpret) limit 120 "$fledge" run --interpret "$f" >"$dir/out" 2>&1; st=$? ;;
            build)
                "$fledge" build "$f" -o "$dir/p" >/dev/null 2>&1 || { fail "build $f"; continue; }
                limit 120 "$dir/p" >"$dir/out" 2>&1; st=$? ;;
        esac
        if [ "$code" = exit ]; then
            want=$(echo "$head" | awk '{print $4}')
            [ $st = "$want" ] || fail "$mode $f: exit $st, want $want"
            continue
        fi
        [ $st = 101 ] || { fail "$mode $f: exit $st, want 101 (124 is a hang): $(head -c 300 "$dir/out")"; continue; }
        grep -q "$code" "$dir/out" || fail "$mode $f: want $code: $(head -c 300 "$dir/out")"
        [ -z "$text" ] || grep -qF -- "$text" "$dir/out" || { [ -n "$alt" ] && grep -qF -- "$alt" "$dir/out"; } ||
            fail "$mode $f: without \"$text\": $(head -c 300 "$dir/out")"
    done
done
if [ $tsan = 1 ]; then # requests of an http server in coroutines, which wait and go on
    "$fledge" build --release --emit-c "$dir/all.c" "$here/net/waits.fdg" -o "$dir/all" >"$dir/log" 2>&1 &&
    clang -O1 -g -fsanitize=thread -w "$dir/all.c" -o "$dir/tsan" -lm -lpthread >"$dir/log" 2>&1 &&
    FLEDGE_TEST_SANITIZED=1 limit 400 python3 "$here/net/waits.py" "$dir/tsan" >"$dir/log" 2>&1 || fail "tsan net/waits.fdg: $(head -c 3000 "$dir/log")"
fi
[ $bad = 0 ] && echo "threads: all passed"
exit $bad
