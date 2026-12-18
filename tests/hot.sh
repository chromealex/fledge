#!/bin/bash
# Hot reload (EXPERIMENTAL, spec/hot.md): `fledge watch --hot` with machine code and with the interpreter, and
# fledge_reload of the embedding API. A long loop keeps its state while a function it calls is edited; edits
# with errors are rejected while it runs; a changed struct restarts it.
# Usage: tests/hot.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
dir=$(mktemp -d)
watcher=
trap '[ -n "$watcher" ] && kill $watcher 2>/dev/null; touch "$dir/stop"; rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

# --- embedding: fledge_reload from a host function while a call runs
lib=$(dirname "$fledge")/libfledge.a
libs="-lm"
[ "$(uname)" = Linux ] && libs="$libs -lpthread -ldl"
case "$(uname -s)" in MINGW* | MSYS*) libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" ;; esac
if cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/tests/hot/host.c" "$lib" $libs -o "$dir/host"; then
    out=$("$dir/host" 2>&1 | tr -d '\r')
    want='bad: 1 {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0002","message":"expected a value, found `}`","line":3,"col":1,"end_col":2,"source":"}"}]}
types: 2 {"ok":false,"restart":{"what":"struct","name":"P","why":"its fields, their types or how it is stored changed"}}
header: 2 {"ok":false,"restart":{"what":"fn","name":"step","why":"its parameter or result types changed, or it is an extern fn that changed"}}
keeps: 2 {"ok":false,"restart":{"what":"fn","name":"keep","why":"now stores into or grows data made before it was called; loops of running code free memory by that (spec/memory.md)"}}
v2: 0
run: 307010
twice: 42
run again: 200004'
    [ "$out" = "$want" ] || { fail "embedded reload:"; diff <(echo "$want") <(echo "$out"); }
else
    fail "build tests/hot/host.c"
fi

# --- fledge watch --hot
cd "$dir" || exit 1
# Waits up to 10 s for `cond` to hold; `r` and `t` are the rounds and the total the program wrote last.
until_() {
    for _ in $(seq 100); do
        r= t=
        { read -r r t < state; } 2>/dev/null
        [ -n "$t" ] && eval "$1" && return 0
        sleep 0.1
    done
    fail "$mode: waited for $1 (rounds ${r:-none}, total ${t:-none}): $(cat err)"
    return 1
}
logged() { # waits up to 10 s for line $2 of the log to contain $1
    for _ in $(seq 100); do
        sed -n "${2}p" err | grep -qF "$1" && return 0
        sleep 0.1
    done
    fail "$mode: no $1 in line $2 of the log: $(cat err)"
}
for mode in jit interpret; do
    flag=; [ $mode = interpret ] && flag=--interpret
    rm -f stop state out err
    printf 'fn step(t: long) -> long {\n\treturn t + 1\n}\n' > lib.fdg
    printf 'use time\nuse lib\n\nstruct S {\n\ta: int\n}\n\nfn main() {\n\tvar total: long = 0\n\tvar rounds = 0\n\tlet s = S { a: 0 }\n\twhile !file_exists("stop") {\n\t\ttotal = lib.step(total)\n\t\trounds += 1\n\t\ts.a += 1\n\t\twrite_file("state", $"{rounds} {total}")\n\t\ttime.sleep(5)\n\t}\n\tprint($"done {s.a}")\n}\n' > w.fdg
    "$fledge" watch --hot $flag w.fdg > out 2> err &
    watcher=$!
    until_ '[ "$r" -ge 3 ]' || continue
    # the loop goes on with the new step and the total it had
    printf 'fn step(t: long) -> long {\n\treturn t + 1000\n}\n' > lib.fdg
    logged '{"hot":"reloaded","changed":["step"],"added":[],"removed":[]' 1
    until_ '[ $((t / 1000)) -ge 2 ]' && [ $((t % 1000)) -lt 3 ] && fail "$mode: state lost at the reload: rounds $r, total $t"
    # an edit with an error is rejected; the program runs on
    printf 'fn step(t: long) -> long {\n\treturn t +\n}\n' > lib.fdg
    logged '{"hot":"rejected","file":"w.fdg","errors":[{"code":"FDG0002"' 2
    r0=$r
    until_ "[ \$r -gt $((r0 + 3)) ]"
    # a new function, and a step that calls it
    printf 'fn step(t: long) -> long {\n\treturn t + more()\n}\n\nfn more() -> long {\n\treturn 1000000\n}\n' > lib.fdg
    logged '{"hot":"reloaded","changed":["step"],"added":["more"],"removed":[]' 3
    until_ '[ $((t / 1000000)) -ge 2 ]' && [ $((t % 1000000)) -lt 1000 ] && fail "$mode: state lost at the second reload: total $t"
    # a struct with another field: the program starts again
    sed 's/S { a: 0 }/S { a: 0, b: 1 }/; s/^struct S {$/struct S {\
	b: int/' w.fdg > w2 && mv w2 w.fdg
    logged '{"hot":"restart","reason":{"what":"struct","name":"S"' 4
    logged '{"watch":"run","exit":75,"files":2}' 5
    until_ '[ $((t % 1000000)) = 0 ] && [ "$r" -ge 1 ]'
    touch stop
    logged '{"watch":"run","exit":0,"files":2}' 6
    [ "$(head -c 5 out)" = "done " ] || fail "$mode: output $(cat out)"
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
done
exit $bad
