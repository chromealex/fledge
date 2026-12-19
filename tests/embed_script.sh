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
# run a command for at most $1 seconds: a hang fails the test instead of holding a job slot
limit() {
    local secs=$1; shift
    "$@" & local pid=$!
    ( sleep "$secs"; kill -9 $pid 2>/dev/null && echo "FAIL timeout after ${secs}s: $*" >&2 ) & local guard=$!
    wait $pid; local r=$?
    kill $guard 2>/dev/null; wait $guard 2>/dev/null
    return $r
}
bad=0
cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/tests/embed/script.c" "$lib" $libs -o "$dir/script" || { echo "FAIL build"; exit 1; }
for jit in 0 1; do
    limit 60 "$dir/script" "$root/tests/embed" $jit > "$dir/out" 2>&1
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
        out=$(limit 30 "$dir/bind" $jit 2>&1)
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
out=$(limit 30 "$dir/serve" 2>&1)
case "$out" in
"200 from the handler"*'"code":"FDG1027"'*'`spawn` and `parallel` do not run'*) ;;
*) echo "FAIL server in machine code: $out"; bad=1 ;;
esac
[ $bad = 0 ] && echo "embed_script: ok"
exit $bad
