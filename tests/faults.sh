#!/bin/bash
# A bad memory access is FDG1033, with its address, and ends the process at once, also in tests, http handlers and jobs.
# A stack that is full is FDG1009, which ends only the test, request or job. In all modes and on each kind of thread
# (main, parallel loops, `parallel`, `spawn`, http handlers, jobs). C code makes the bad accesses.
# Usage: tests/faults.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && kill $pid 2>/dev/null; rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

cat > bad.c <<'C'
#include <stdint.h>
#include <stdlib.h>
int poke(int64_t at) { *(volatile int *)(uintptr_t)at = 1; return 1; }
int peek(int64_t at) { return *(volatile int *)(uintptr_t)at; }
/* a frame larger than any guard page, as C code has it */
int wide(int n) { volatile char b[200000]; b[0] = (char)n; return n < 0 ? 0 : wide(n + 1) + b[0]; }
C
cat > p.fdg <<'FLEDGE'
link "bad.c"

extern fn poke(at: long) -> int
extern fn peek(at: long) -> int
extern fn wide(n: int) -> int

// two calls, so that no compiler turns it into a loop
fn forever(n: int) -> int {
	return forever(n+1)+forever(n+2)
}

// the fault: an address for the numbers, else a stack that is too small
fn hit(what: str) -> int {
	if what=="null" {
		return peek(0)
	}
	if what=="write" {
		return poke(4096)
	}
	if what=="high" {
		return peek(81985529216486895)
	}
	if what=="wide" {
		return wide(0)
	}
	return forever(0)
}

// one item of a long loop has the fault
fn item(x: int, what: str) -> int {
	if x==2900000 {
		return hit(what)
	}
	return x%7
}

fn main() {
	let what = args()[1]
	let on = args()[0]
	print("before")
	if on=="main" {
		print(hit(what))
	}
	if on=="loop" {
		print(sum(map(range(0, 3000000), x => item(x, what))))
	}
	if on=="parallel" {
		parallel {
			let a = hit(what)
			let b = len(what)
		}
		print(a+b)
	}
	if on=="spawn" {
		let t = spawn hit(what)
		print(wait(t))
	}
}
FLEDGE
"$fledge" build p.fdg -o debug > log || fail "build: $(cat log)"
"$fledge" build --release p.fdg -o release > log || fail "build --release: $(cat log)"
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
text='"code":"FDG1033","message":"bad memory access: a bug in Fledge or in C code the program calls"'
deep='"code":"FDG1009","message":"stack overflow: recursion is too deep"'
over=${deep%\"} # `parallel` adds the line
# mode, thread, fault, expected error; optional: the number of runs
try() {
    local k code
    for k in $(seq "${5:-1}"); do
        case $1 in
        run) "$fledge" run p.fdg "$2" "$3" > out 2> err ;;
        vm) "$fledge" run --interpret p.fdg "$2" "$3" > out 2> err ;;
        tree) FLEDGE_TREE=1 "$fledge" run --interpret p.fdg "$2" "$3" > out 2> err ;;
        *) "./$1" "$2" "$3" > out 2> err ;;
        esac
        code=$?
        # Windows: what stdio has not written yet is lost with a bad access
        { [ "$(tr -d '\r' < out)" = before ] || { [ -n "$win" ] && [ "$4" != "$over" ]; }; } && [ $code = 101 ] &&
            [ "$(grep -cF "{\"ok\":false,\"runtime_error\":{$4" err)" = 1 ] || { fail "$1, $2, $3: exit $code $(head -c 400 out err)"; return; }
    done
}
for mode in run vm tree debug release; do
    for on in main loop parallel spawn; do
        try $mode $on null "$text,\"address\":\"0x0\"}" 2
        try $mode $on write "$text,\"address\":\"0x1000\"}"
        try $mode $on deep "$over" 2
    done
    # no pointer can have this address; x86-64 does not tell which one it was
    try $mode main high "$text"
    try $mode main wide "$over"
done
# no limit of the stack: the thread has no known end then. No recursion here, it would take all memory of the machine
if [ "$(uname)" = Linux ]; then
    for mode in run debug release; do
        for on in main parallel spawn; do (ulimit -s unlimited 2> /dev/null || exit 0; try $mode $on null "$text"; exit $bad) || bad=1; done
    done
fi
# where calls are kept: the function that runs
"$fledge" build -g p.fdg -o traced > log || fail "build -g: $(cat log)"
for cmd in "$fledge run --trace p.fdg" "$fledge run --interpret --trace p.fdg" ./traced; do
    $cmd main null > out 2> err
    grep -qF "$text,\"address\":\"0x0\",\"function\":\"hit\"}" err || fail "$cmd: no place: $(cat err)"
done

# tests: an overflow ends only its test; a bad access ends the report there, with the tests that were not run
{
    sed '/^fn main/,$d' p.fdg
    printf 'test "deep" {\n\tassert hit("deep")==1\n}\ntest "fine" {\n\tassert 1==1\n}\ntest "bad" {\n\tassert hit("null")==1\n}\ntest "later" {\n\tassert 1==1\n}\n'
} > t.fdg
{
    sed '/^fn main/,$d' p.fdg
    printf 'test "loop" {\n\tassert sum(map(range(0, 3000000), x => item(x, "null")))==1\n}\n'
} > l.fdg
for mode in "" --interpret; do
    "$fledge" test $mode t.fdg > out 2> err; code=$?
    [ $code = 1 ] && [ "$(tr -d '\r' < out)" = "{\"ok\":false,\"passed\":1,\"failed\":2,\"not_run\":1,\"tests\":[{\"name\":\"deep\",\"ok\":false,\"error\":{$deep}},{\"name\":\"bad\",\"ok\":false,\"error\":{$text,\"address\":\"0x0\"}}]}" ] || fail "test $mode: $code $(cat out err)"
    "$fledge" test $mode l.fdg > out 2> err; code=$?
    [ $code = 1 ] && [ "$(tr -d '\r' < out)" = "{\"ok\":false,\"passed\":0,\"failed\":1,\"not_run\":0,\"tests\":[{\"name\":\"loop\",\"ok\":false,\"error\":{$text,\"address\":\"0x0\"}}]}" ] || fail "test $mode, loop: $code $(cat out err)"
done

# a server and jobs: the overflow ends only its request or job, the bad access the process
cat > s.fdg <<'FLEDGE'
use http

link "bad.c"

extern fn peek(at: long) -> int

fn forever(n: int) -> int {
	return forever(n+1)+forever(n+2)
}

fn handle(r: http.Request) -> http.Response {
	if r.path=="/bad" {
		return http.text(200, str(peek(0)))
	}
	if r.path=="/deep" {
		return http.text(200, str(forever(0)))
	}
	return http.text(200, "fine")
}

fn main() {
	http.serve(int(args()[0]), handle)?
}
FLEDGE
cat > ask.py <<'PY'
import http.client, sys, time
def ask(path):
    for k in range(200):
        try:
            c = http.client.HTTPConnection("127.0.0.1", int(sys.argv[1]), timeout=60)
            c.request("GET", path)
            return c.getresponse().status
        except ConnectionRefusedError:
            time.sleep(0.1)
        except (http.client.HTTPException, OSError):
            return "gone"
print(*[ask(p) for p in ["/", "/deep", "/", "/deep", "/bad"]])
PY
cat > j.fdg <<'FLEDGE'
use jobs

link "bad.c"

extern fn peek(at: long) -> int

fn forever(n: int) -> int {
	return forever(n+1)+forever(n+2)
}

fn deep() {
	print(forever(0))
}

fn bad() {
	print(peek(0))
}

fn later() {
	print("went on")
}

fn main() {
	jobs.after(0.0, deep)
	jobs.after(0.5, bad)
	jobs.after(1.0, later)
	jobs.wait()
	print("went on")
}
FLEDGE
"$fledge" build s.fdg -o sdebug > log || fail "build server: $(cat log)"
"$fledge" build --release s.fdg -o srelease > log || fail "build --release server: $(cat log)"
"$fledge" build j.fdg -o jdebug > log || fail "build jobs: $(cat log)"
"$fledge" build --release j.fdg -o jrelease > log || fail "build --release jobs: $(cat log)"
for mode in run debug release; do
    port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])' | tr -d '\r')
    if [ $mode = run ]; then "$fledge" run s.fdg "$port" 2> err & else "./s$mode" "$port" 2> err & fi
    pid=$!
    got=$(python3 ask.py "$port" 2>&1 | tr -d '\r')
    [ "$got" = "200 500 200 500 gone" ] || { fail "http, $mode: $got $(head -c 600 err)"; kill $pid; }
    wait $pid; code=$?; pid=
    [ $code = 101 ] && [ "$(grep -cF "$text" err) $(grep -c FDG1009 err)" = "1 2" ] || fail "http, $mode: exit $code $(head -c 600 err)"
    if [ $mode = run ]; then "$fledge" run j.fdg > out 2> err; else "./j$mode" > out 2> err; fi
    code=$?
    [ $code = 101 ] && [ "$(grep -cF "$text" err) $(grep -c FDG1009 err)" = "1 1" ] && ! grep -q 'went on' out || fail "jobs, $mode: exit $code $(head -c 600 out err)"
done
# Fledge inside another program never installs a handler for this: a fault stays with the host, whose handler ends it
# with 42 here, also after http.start
cat > lib.fdg <<'FLEDGE'
use http

link "bad.c"

extern fn peek(at: long) -> int

fn handle(r: http.Request) -> http.Response {
	return http.text(200, "fine")
}

@export fn serve() -> bool {
	if let s = http.start(0, handle) {
		return true
	}
	return false
}

@export fn touch(at: long) -> int {
	return peek(at)
}
FLEDGE
cat > host.c <<'C'
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#ifdef _WIN32
#include <windows.h>
static LONG WINAPI mine(EXCEPTION_POINTERS *e) { (void)e; TerminateProcess(GetCurrentProcess(), 42); return 0; }
static void guard(void) { SetUnhandledExceptionFilter(mine); }
static int kept(void) { return 1; }
#else
#include <unistd.h>
static void mine(int s) { (void)s; _exit(42); }
static void guard(void) { signal(SIGSEGV, mine); signal(SIGBUS, mine); }
static int kept(void) {
    struct sigaction a, b;
    sigaction(SIGSEGV, 0, &a); sigaction(SIGBUS, 0, &b);
    return a.sa_handler == mine && b.sa_handler == mine;
}
#endif
#ifdef LIB
#include "lib.h"
int main(void) {
    guard();
    if (!serve() || !kept()) return 3;
    return touch(0);
}
#else
#include "fledge.h"
int peek(int64_t at) { return *(volatile int *)(uintptr_t)at; }
static const char *src = "use http\nfn handle(r: http.Request) -> http.Response {\n\treturn http.text(200, \"fine\")\n}\n"
    "fn serve() -> bool {\n\tif let s = http.start(0, handle) {\n\t\treturn true\n\t}\n\treturn false\n}\n"
    "fn forever(n: int) -> int {\n\treturn forever(n+1)+forever(n+2)\n}\nfn touch(at: long) -> int {\n\treturn peek(at)\n}\n";
int main(int argc, char **argv) {
    (void)argv;
    int jit = argc > 1;
    char *err = 0;
    fledge_value v = fledge_none(), at = fledge_int(0);
    guard();
    fledge_context *c = fledge_context_new();
    if (fledge_context_jit(c, jit) || fledge_allow(c, "all", 0) || fledge_extern(c, "fn peek(at: long) -> int", (const void *)peek)) return 4;
    fledge_program *p = fledge_context_compile(c, src, &err);
    if (!p) { puts(err); return 5; }
    if (jit) { if (fledge_call(p, "serve", 0, 0, &v, &err) || !v.i) { puts(err ? err : "no server"); return 6; } }
    else if (fledge_call(p, "forever", &at, 1, &v, &err) != 101) return 7; /* FDG1009, from the count of calls */
    else puts(err);
    fflush(stdout);
    if (!kept()) return 3;
    return fledge_call(p, "touch", &at, 1, &v, &err);
}
#endif
C
"$fledge" build --lib shared lib.fdg -o lib_shared.so > log || fail "build --lib shared: $(head -c 400 log)"
for mode in "" --release; do
    "$fledge" build $mode --lib static lib.fdg -o liblib.a > log || { fail "build $mode --lib: $(cat log)"; continue; }
    link=$(python3 -c 'import json, sys; print(*json.loads(sys.stdin.read().strip().splitlines()[-1])["link"])' < log | tr -d '\r')
    cc -w -DLIB -I. host.c liblib.a $link -o hostlib 2> log || { fail "link $mode --lib: $(cat log)"; continue; }
    ./hostlib > out 2>&1; code=$?
    [ $code = 42 ] || fail "--lib $mode: exit $code $(head -c 400 out)"
done
embed=$(dirname "$fledge")/libfledge.a
if [ -z "$win" ] && [ -f "$embed" ]; then
    libs="-lm -lpthread"; [ "$(uname)" = Linux ] && libs="$libs -ldl"
    if cc -w -I"$root/include" host.c "$embed" $libs -o hostc 2> log; then
        ./hostc > out 2>&1; code=$?
        [ $code = 42 ] && grep -q FDG1009 out || fail "C API: exit $code $(head -c 400 out)"
        ./hostc jit > out 2>&1; code=$?
        [ $code = 42 ] || fail "C API, machine code: exit $code $(head -c 400 out)"
    else
        fail "link with libfledge.a: $(cat log)"
    fi
fi

# Work arrays lie on the stack of their function (spec/memory.md). A C compiler must not make such a function a part of one
# that calls itself: each call would have the arrays then, and this depth would be too much
cat > deep.fdg <<'FLEDGE'
fn odd(n: int) -> int {
	if n==0 { return 1 }
	var r = 1
	if n%5000==7 { r += step1(n%1000) }
	return (even(n-1)*3+r)%1000003
}
fn even(n: int) -> int {
	if n==0 { return 0 }
	return (odd(n-1)*7+n%5)%1000003
}
fn step1(x: int) -> int {
	let a = array(240, x)
	for i in 1..240 { a[i] = (a[i-1]*17+i)%1013 }
	return a[x%240]+step2(x+a[1])
}
fn step2(x: int) -> int {
	let a = array(240, x)
	for i in 1..240 { a[i] = (a[i-1]*17+i+1)%1013 }
	return a[x%240]+step3(x+a[1])
}
fn step3(x: int) -> int {
	let a = array(240, x)
	for i in 1..240 { a[i] = (a[i-1]*17+i+2)%1013 }
	return a[x%240]
}

fn main() { print(odd(12000)) }
FLEDGE
want=$("$fledge" run deep.fdg 2>&1)
got=$("$fledge" build --release deep.fdg -o deep > err 2>&1 && ./deep 2>&1)
[ -n "$want" ] && [ "$got" = "$want" ] || fail "arrays on the stack below a deep recursion: $got, not $want $(head -c 400 err)"
exit $bad
