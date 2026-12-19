#!/bin/bash
# The runtime for one thread (TN_ONE_THREAD in src/runtime.c): programs that start no thread get it in release
# builds; every program that may have a second thread, however it gets there, has thread-local state.
# Usage: tests/one_thread.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cd "$dir" || exit 1

# Windows has only the runtime with threads (build.rs): there every program gets that one
case "$OSTYPE" in msys*|cygwin*|win32*) win=1 ;; *) win= ;; esac

# want "one thread"|threads NAME, the program in NAME.fdg: the runtime it gets, and the output of `fledge run`
want() {
    [ -n "$win" ] && set -- threads "$2" "$3"
    "$fledge" build --release --time "$2.fdg" -o prog 2> time.txt > log.txt || { fail "$2 does not build: $(head -c 600 log.txt)"; return; }
    got=$(sed -n 's/^runtime: //p' time.txt | tail -1)
    [ "$got" = "$1" ] || fail "$2: built for $got, wanted $1"
    ./prog > out.txt 2>&1 || fail "$2 stopped: $(head -c 600 out.txt)"
    "$fledge" run "$2.fdg" > run.txt 2>&1
    cmp -s out.txt run.txt || fail "$2: $(head -c 300 out.txt) instead of $(head -c 300 run.txt)"
    # and when the compiler takes it for a program with one thread, the linker finds a thread that starts
    [ -n "$3" ] || return
    FLEDGE_TEST_ONE_THREAD=1 "$fledge" build --release --time "$2.fdg" -o prog 2> time.txt > log.txt || { fail "$2 does not build with FLEDGE_TEST_ONE_THREAD: $(head -c 600 log.txt)"; return; }
    [ "$(sed -n 's/^runtime: //p' time.txt | tail -1)" = threads ] || fail "$2: the linker did not see the thread"
    ./prog > out.txt 2>&1
    cmp -s out.txt run.txt || fail "$2 after the linker saw the thread: $(head -c 300 out.txt)"
}

cat > plain.fdg <<'E'
use encoding
use regex

struct P {
	name: str,
	n: long,
}

fn main() {
	var m: {str: long} = {}
	for i in 0..1000 {
		m["k"+str(i%7)] = get(m, "k"+str(i%7), 0)+i
	}
	var ps: [P] = []
	for k in keys(m) {
		push(ps, P { name: k, n: m[k] })
	}
	print(len(ps))
	print(ps[3].name+" "+str(ps[3].n)+" "+encoding.hex(ps[3].name))
	print(regex.is_match("a+b", "xaab"))
}
E
want "one thread" plain

cat > for.fdg <<'E'
fn main() {
	var total: long = 0
	parallel for i in 0..200_000 {
		total += len(str(i))
	}
	print(total)
}
E
want threads for linker

cat > task.fdg <<'E'
fn work(s: str) -> str {
	var out = ""
	for i in 0..1000 {
		out = out+s
	}
	return out
}

fn main() {
	let a = spawn work("ab")
	let b = spawn work("cde")
	print(len(wait(a)+wait(b)))
}
E
want threads task linker

cat > sorts.fdg <<'E'
fn main() {
	let k = 7
	var xs: [int] = []
	for i in 0..50_000 {
		push(xs, i*7919%50_021)
	}
	sort_by(xs, (a, b) => a%k<b%k || a%k==b%k && a<b)
	print(xs[0]+xs[49_999])
	sort(xs)
	print(xs[25_000])
}
E
want threads sorts

cat > inline.fdg <<'E'
fn main() {
	let k = 3
	let xs = range(0, 300_000)
	print(sum(map(xs, x => long(x)*k%1001)))
	print(len(filter(xs, x => x%k==0)))
}
E
want threads inline

# a thread behind a module of the program, which gets a function to call
mkdir -p far
cat > far/work.fdg <<'E'
fn each(f: fn(int) -> int) -> int {
	let t = spawn f(20)
	return f(1)+wait(t)
}
E
cat > far/main.fdg <<'E'
use work

fn main() {
	let k = 2
	print(work.each(x => x*k))
}
E
(cd far && "$fledge" check main.fdg > ../log.txt 2>&1) && { mv far/* .; mv main.fdg deep.fdg; want threads deep linker; } || fail "deep: $(head -c 400 log.txt)"

# standard modules with threads of their own, with a function to call
cat > job.fdg <<'E'
use jobs

fn main() {
	let k = 5
	jobs.after(0.0, () => print(k))
	jobs.wait()
}
E
want threads job linker

# every place of the runtime that catches errors registers that (tn_catcher), else the error ends the program
awk '/tn_guard = &|tn_catching = 1/ && before !~ /TN_CATCHES\(\)/ { print "line " NR ": " $0; bad = 1 } { before = $0 } END { exit bad }' "$here/../src/runtime.c" > log.txt || fail "no TN_CATCHES() before: $(cat log.txt)"

# modules whose C starts threads or may be called from one, even when the program only names them
mods="http jobs process"
[ "$(uname)" = Darwin ] && mods="$mods window audio"
for m in $mods; do
    printf 'use %s\n\nfn main() {\n\tprint(1)\n}\n' "$m" > "use_$m.fdg"
    want threads "use_$m"
done

# a C file, whose thread calls back
cat > call.c <<'E'
#include <pthread.h>
#include <stdint.h>
static void *f;
static int32_t got;
static void *go(void *x) { (void)x; got = ((int32_t (*)(void *, int32_t)) *(void **)f)(f, 4); return 0; }
int32_t call_far(void *g) { pthread_t t; f = g; pthread_create(&t, 0, go, 0); pthread_join(t, 0); return got; }
E
cat > back.fdg <<'E'
link "call.c"
extern fn call_far(f: fn(int) -> int) -> int

fn main() {
	let k = 10
	print(call_far(x => x*k))
}
E
want threads back

# C functions that get a function or a pointer
cat > libc.fdg <<'E'
extern fn puts(s: ptr) -> int
extern fn labs(x: long) -> long

fn main() {
	print(labs(-3))
}
E
want threads libc
sed -i.bak '/puts/d' libc.fdg
want "one thread" libc

# a C file with a thread that gets only numbers cannot call Fledge code
cat > own.c <<'E'
#include <pthread.h>
#include <stdint.h>
static void *go(void *x) { *(int32_t *)x *= 2; return 0; }
int32_t twice(int32_t n) { pthread_t t; pthread_create(&t, 0, go, &n); pthread_join(t, 0); return n; }
E
cat > own.fdg <<'E'
link "own.c"
extern fn twice(n: int) -> int

fn main() {
	print(twice(21))
}
E
want "one thread" own

# the thread starts in a package that the program depends on
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t
for p in plus back2; do
    mkdir -p "src/$p" "app-$p"
    printf '[package]\nname = "%s"\nversion = "1.0.0"\n' "$p" > "src/$p/fledge.toml"
done
printf 'fn total(n: int) -> int {\n\treturn n * 2\n}\n' > src/plus/plus.fdg
printf 'fn half(n: int) -> int {\n\treturn n / 2\n}\n\nfn total(n: int) -> int {\n\tlet t = spawn half(n)\n\treturn wait(t)\n}\n' > src/back2/back2.fdg
for p in plus back2; do
    (cd "src/$p" && git init -q . && git add . && git commit -qm one && git tag v1.0.0) || fail "git for $p"
    printf 'use %s\n\nfn main() {\n\tprint(%s.total(40))\n}\n' "$p" "$p" > "app-$p/app.fdg"
    (cd "app-$p" && "$fledge" add "$dir/src/$p" > add.txt 2>&1) || fail "add $p: $(cat "app-$p/add.txt")"
    cp "app-$p/app.fdg" "app-$p/$p-app.fdg"
done
cd app-plus && want "one thread" plus-app
cd ../app-back2 && want threads back2-app
cd ..

# errors keep their places with both runtimes
cat > err.fdg <<'E'
fn main() {
	let a = [1, 2, 3]
	print(a[int("3")])
}
E
for n in "" 'extern fn puts(s: ptr) -> int'; do
    { cat err.fdg; echo "$n"; } > err2.fdg
    "$fledge" build --release err2.fdg -o prog > log.txt 2>&1
    ./prog > out.txt 2>&1; st=$?
    "$fledge" run err2.fdg > run.txt 2>&1
    [ $st = 101 ] && cmp -s out.txt run.txt || fail "error: $st $(cat out.txt) instead of $(cat run.txt)"
done

[ $bad = 0 ] && echo "one_thread: all passed"
exit $bad
