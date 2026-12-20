#!/bin/bash
# Embedding for game scripts (spec/embedding.md): tests/embed/script.c with script.fdg must print script.out, in the
# interpreter and as machine code; tools/fledge_bind.py must make bindings that compile and work.
# Usage: tests/embed_script.sh [path to fledge]; libfledge.a is next to it.
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP embed_script: coroutines and machine code are tested on Unix"; exit 0 ;; esac
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
libs="-lm -lpthread"
[ "$(uname)" = Linux ] && libs="$libs -ldl"
. "$root/tests/lib/limit.sh"
. "$root/tests/lib/skip.sh"
bad=0
cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/tests/embed/script.c" "$lib" $libs -o "$dir/script" || { echo "FAIL build"; exit 1; }
for jit in 0 1; do
    limit 120 "$dir/script" "$root/tests/embed" $jit > "$dir/out" 2>&1
    sed "s/^machine code: .*/machine code: $jit/" "$root/tests/embed/script.out" > "$dir/want"
    diff -q "$dir/want" "$dir/out" > /dev/null || { echo "FAIL script (jit $jit)"; diff "$dir/want" "$dir/out" | head -8 | sed "s/^/FAIL | /"; bad=1; }
done
# bindings from a C header
if command -v clang > /dev/null && command -v python3 > /dev/null; then
    cp "$root/tests/embed/bind_api.h" "$root/tests/embed/bind.c" "$dir/"
    (cd "$dir" && python3 "$root/tools/fledge_bind.py" bind_api.h -o bind_api_bind.c > bind.json) || { echo "FAIL fledge_bind.py"; bad=1; }
    grep -q '"skipped": \["struct Matrix: field m has type float\[16\]", "fmt: variadic"\]' "$dir/bind.json" || { echo "FAIL bind skipped list"; cat "$dir/bind.json"; bad=1; }
    for jit in 0 1; do
        cc -O2 -Wall -Wno-unused-parameter -I"$root/include" -I"$dir" "$dir/bind.c" "$dir/bind_api_bind.c" "$lib" $libs -o "$dir/bind" || { echo "FAIL build bind"; bad=1; break; }
        out=$(limit 120 "$dir/bind" $jit 2>&1)
        want='bound: 0
moved: 3.5 2.0 | 11.5 4.0
names: hero orc
nearest: 1
first hp: 70'
        [ "$out" = "$want" ] || { echo "FAIL bind (jit $jit)"; diff <(echo "$want") <(echo "$out"); bad=1; }
    done
else
    echo "SKIP embed_script bindings from a C header: no clang or no python3"
fi
# machine code may start an http server, whose handler is a copy of the function value; threads stay refused
cat > "$dir/serve.c" <<'C'
#include <stdio.h>
#include "fledge.h"
static const char *src = "use http\nfn serve(word: str) -> int {\n\tif let s = http.start(0, r => http.text(200, word)) {\n"
    "\t\tif let r = http.get($\"http://127.0.0.1:{s.port}/\") {\n\t\t\tprint($\"{r.status} {r.body}\")\n\t\t}\n\t}\n\treturn 0\n}\n"
    "fn work(n: int) -> int {\n\treturn n+1\n}\nfn thread() -> int {\n\tlet t = spawn work(1)\n\treturn wait(t)\n}\n";
int main(void) {
    char *err = 0;
    fledge_value v = fledge_none(), word = fledge_str("from the handler");
    fledge_context *c = fledge_context_new();
    if (fledge_context_jit(c, 1) || fledge_allow(c, "all", 0)) return 2;
    fledge_program *p = fledge_context_compile(c, src, &err);
    if (!p) { puts(err); return 3; }
    if (fledge_call(p, "serve", &word, 1, &v, &err)) puts(err);
    if (fledge_call(p, "thread", 0, 0, &v, &err)) puts(err);
    return 0;
}
C
cc -O2 -I"$root/include" "$dir/serve.c" "$lib" $libs -o "$dir/serve" || { echo "FAIL build serve"; bad=1; }
out=$(limit 120 "$dir/serve" 2>&1)
case "$out" in
"200 from the handler"*'"code":"FDG1027"'*'`spawn` and `parallel` do not run'*) ;;
*) echo "FAIL server in machine code: $out"; bad=1 ;;
esac
# a coroutine that waits in a transaction of sqlite keeps it when it goes on on another thread, and one that is freed
# there gives it back
cat > "$dir/tx.c" <<'C'
#include <stdio.h>
#include <pthread.h>
#include "fledge.h"
static const char *src = "use sqlite\n\nfn work(path: str, keep: bool) -> int! {\n\tlet db = sqlite.open(path)?\n"
    "\tsqlite.run(db, \"CREATE TABLE IF NOT EXISTS t(k TEXT)\", [])?\n\tsqlite.begin(db)?\n"
    "\tsqlite.run(db, \"INSERT INTO t VALUES ('a')\", [])?\n\twait(1)\n\tsqlite.run(db, \"INSERT INTO t VALUES ('b')\", [])?\n"
    "\tif keep { sqlite.commit(db)? } else { sqlite.rollback(db)? }\n\treturn len(sqlite.rows(db, \"SELECT k FROM t\", [])?)\n}\n"
    "fn start(path: str, keep: bool) -> int {\n\tmatch work(path, keep) {\n\t\tok(n) => return n\n\t\terr(e) => { print(e) }\n\t}\n\treturn -1\n}\n";
static fledge_value h_wait(void *u, const fledge_value *a, int32_t n) { fledge_yield(a[0]); return fledge_none(); }
static void *step(void *co) {
    fledge_value v = fledge_none();
    char *err = 0;
    int r = fledge_co_resume(co, fledge_none(), &v, &err);
    if (r == 0) printf("rows: %lld\n", (long long)v.i); else if (r != 2) puts(err);
    return 0;
}
static void on_thread(void *co) { fflush(stdout); pthread_t t; pthread_create(&t, 0, step, co); pthread_join(t, 0); }
int main(int argc, char **argv) {
    char *err = 0;
    fledge_context *c = fledge_context_new();
    fledge_context_jit(c, argv[1][0] == '1');
    fledge_allow(c, "all", 0);
    fledge_context_host(c, "fn wait(n: int)", h_wait, 0);
    fledge_program *p = fledge_context_compile(c, src, &err);
    if (!p) { puts(err); return 3; }
    fledge_value a[2] = { fledge_str(":memory:"), fledge_int(0) };
    a[1].kind = FLEDGE_BOOL;
    for (int keep = 0; keep < 2; keep++) {
        a[1].i = keep;
        fledge_co *co = fledge_co_new(p, "start", a, 2, &err);
        step(co); on_thread(co);
        fledge_co_free(co);
    }
    a[0] = fledge_str(argv[2]);
    fledge_co *co = fledge_co_new(p, "start", a, 2, &err);
    on_thread(co);
    fledge_co_free(co); // it waits in its transaction
    co = fledge_co_new(p, "start", a, 2, &err);
    step(co); on_thread(co);
    fledge_co_free(co);
    return 0;
}
C
cc -O2 -I"$root/include" "$dir/tx.c" "$lib" $libs -o "$dir/tx" || { echo "FAIL build tx"; bad=1; }
for jit in 0 1; do
    rm -f "$dir/tx.db"
    out=$(limit 120 "$dir/tx" $jit "$dir/tx.db" 2>&1 | tr -d '\r' | tr '\n' ' ')
    if [ "$out" = "rows: 0 rows: 2 rows: 2 " ]; then continue; fi
    (lib_missing "$out" && echo "SKIP embed_script, transactions of coroutines: no C library $lib") && break
    echo "FAIL transaction of a coroutine (jit $jit): $out"; bad=1
done
# Objective-C objects belong to the thread: waiting in a loop that makes some is an error, and after the loop it is not
if [ "$(uname -s)" = Darwin ]; then
    cat > "$dir/pool.c" <<'C'
#include <stdio.h>
#include "fledge.h"
static const char *src = "use objc\nfn names(n: int, inside: bool) -> int {\n\tvar s = 0\n\tfor i in 0..n {\n"
    "\t\tlet o = objc.nsstr(str(i))\n\t\tif inside { wait(1) }\n\t\ts += len(objc.text(o))\n\t}\n\treturn s\n}\n"
    "fn start(n: int, inside: bool) -> int {\n\tlet a = names(n, inside)\n\twait(1)\n\treturn a+names(n, inside)\n}\n";
static fledge_value h_wait(void *u, const fledge_value *a, int32_t n) { fledge_yield(a[0]); return fledge_none(); }
int main(int argc, char **argv) {
    char *err = 0;
    fledge_context *c = fledge_context_new();
    fledge_context_jit(c, argv[1][0] == '1');
    fledge_allow(c, "all", 0);
    fledge_context_host(c, "fn wait(n: int)", h_wait, 0);
    fledge_program *p = fledge_context_compile(c, src, &err);
    if (!p) { puts(err); return 3; }
    for (int inside = 0; inside < 2; inside++) {
        fledge_value a[2] = { fledge_int(12), fledge_int(inside) }, v = fledge_none();
        a[1].kind = FLEDGE_BOOL;
        fledge_co *co = fledge_co_new(p, "start", a, 2, &err);
        int r = fledge_co_resume(co, fledge_none(), &v, &err);
        if (r == 2) r = fledge_co_resume(co, fledge_none(), &v, &err);
        if (r) printf("%d %s\n", r, err); else printf("%lld\n", (long long)v.i);
        fledge_co_free(co);
    }
    return 0;
}
C
    cc -O2 -I"$root/include" "$dir/pool.c" "$lib" $libs -framework Foundation -lobjc -o "$dir/pool" || { echo "FAIL build pool"; bad=1; }
    for jit in 0 1; do
        out=$(limit 120 "$dir/pool" $jit 2>&1)
        case "$out" in
        28*"101 "*"a coroutine cannot wait while a loop or function around it holds Objective-C objects"*) ;;
        *) echo "FAIL coroutine with Objective-C objects (jit $jit): $out"; bad=1 ;;
        esac
    done
fi
[ $bad = 0 ] && echo "embed_script: ok"
exit $bad
