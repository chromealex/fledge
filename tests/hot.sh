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
    want='bad: 1 {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0002","message":"expected a value, found `}`","at":"3:1-2","source":"}"}]}
types: 2 {"ok":false,"restart":{"what":"struct","name":"P","why":"its fields, their types or how it is stored changed"}}
header: 2 {"ok":false,"restart":{"what":"fn","name":"step","why":"its parameter or result types changed, or it is an extern fn that changed"}}
keeps: 2 {"ok":false,"restart":{"what":"fn","name":"keep","why":"now stores into or grows data made before it was called; loops of running code free memory by that (spec/memory.md)"}}
v2: 0
run: 307010
twice: 42
run again: 200004
replace setter: 0
after setter change: 4001
module only: 1
own is_nan: 0
own is_nan: 42
no module: 0
still own: 42
no is_nan: 0
gone: {"ok":false,"errors":[{"code":"FDG0005","message":"there is no function `is_nan`"}]}
reloads: 3024, then {"ok":false,"restart":{"what":"program","name":"","why":"no room for more new functions in this run; it goes on with the code it has: start it again to take the change"}}
runs on: 1034'
    [ "$out" = "$want" ] || { fail "embedded reload:"; diff <(echo "$want") <(echo "$out"); }
else
    fail "build tests/hot/host.c"
fi

# Reload while two coroutines are stopped in a different program. Cancel one and resume the other.
if cc -O2 -Wall -I"$root/include" "$root/tests/hot/coroutines.c" "$lib" $libs -o "$dir/coroutines"; then
    "$dir/coroutines" || fail "cross-program reload"
else
    fail "build tests/hot/coroutines.c"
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
    # two files with functions of one name: each stays itself
    printf 'fn step(t: long) -> long {\n\treturn t\n}\n' > same.fdg
    printf 'fn step(t: long) -> long {\n\treturn t + 1\n}\n' > lib.fdg
    printf 'use time\nuse lib\nuse same\n\nstruct S {\n\ta: int\n}\n\nfn main() {\n\tvar total: long = 0\n\tvar rounds = 0\n\tlet s = S { a: 0 }\n\twhile !file_exists("stop") {\n\t\ttotal = same.step(lib.step(total))\n\t\trounds += 1\n\t\ts.a += 1\n\t\twrite_file("state", $"{rounds} {total}")\n\t\ttime.sleep(5)\n\t}\n\tprint($"done {s.a}")\n}\n' > w.fdg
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
    logged '{"watch":"run","exit":75,"files":3}' 5
    until_ '[ $((t % 1000000)) = 0 ] && [ "$r" -ge 1 ]'
    touch stop
    logged '{"watch":"run","exit":0,"files":3}' 6
    [ "$(head -c 5 out)" = "done " ] || fail "$mode: output $(cat out)"
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
    # generic functions and structs with the same names in two files: an edit of one reaches all its copies,
    # also the one that the running loop itself calls, whose name has a space
    rm -f state out err stop
    printf 'struct P {\n\tx: int\n}\n\nfn pick[T](v: T, k: int) -> int {\n\treturn k + 1\n}\n' > same.fdg
    printf 'struct P {\n\ty: int\n}\n\nfn pick[T](v: T, k: int) -> int {\n\treturn k * 10\n}\n' > lib.fdg
    printf 'use time\nuse lib\nuse same\n\nfn round() -> int {\n\tlet fs: [fn(int) -> int] = [x => x + 100, x => x + 200]\n\tlet a = fs[0]\n\tlet b = fs[1]\n\treturn lib.pick(same.P { x: 1 }, 1) * lib.pick(lib.P { y: 1 }, 1) + same.pick(lib.P { y: 1 }, 1) + a(0) * b(0)\n}\n\nfn main() {\n\tvar rounds = 0\n\twhile !file_exists("stop") {\n\t\trounds += 1\n\t\tlet m: {str: int} = {}\n\t\twrite_file("state", $"{rounds} {round() + lib.pick(m, 1) * 1000000}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
    "$fledge" watch --hot $flag w.fdg > out 2> err &
    watcher=$!
    if until_ '[ "$t" = 10020102 ]'; then
        sed 's/10/30/' lib.fdg > l2 && mv l2 lib.fdg
        until_ '[ "$t" = 30020902 ]'
        sed 's/k + 1/k + 2/' same.fdg > l2 && mv l2 same.fdg
        until_ '[ "$t" = 30020903 ]'
        sed 's/x + 100/x + 300/' w.fdg > l2 && mv l2 w.fdg
        until_ '[ "$t" = 30060903 ]'
        grep -q '"hot":"reloaded"' err && ! grep -q 'restart\|rejected' err || fail "$mode: same names: $(cat err)"
    fi
    touch stop
    logged '"exit":0' 4
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
    # a change is taken whenever the file was saved: while the program is compiled for the first time or by a reload,
    # with the size and time of the old file, or under another name. The many functions make compiling take a while.
    python3 - <<'PY' > big.fdg
for i in range(4000):
    print(f"fn f{i}(a: int) -> int {{\n\tlet b = map(range(0, a%5), i => i*{i%90})\n\treturn int(sum(b))+{i%90}\n}}\n")
print("fn all(a: int) -> int { return " + "+".join(f"f{i}(a)" for i in range(0, 4000, 40)) + " }")
PY
    printf 'use time\nuse big\nuse part\n\nfn main() {\n\tvar rounds = 0\n\tlet a = big.all(0)\n\twhile !file_exists("stop") {\n\t\trounds += 1\n\t\twrite_file("state", $"{rounds} {part.step()+a-a}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
    part() { printf 'fn step() -> int {\n\treturn %s\n}\n' "$1"; }
    for wait in 0.02 0.1 0.2 0.4; do
        rm -f state out err stop
        part 1 > part.fdg
        "$fledge" run --hot $flag w.fdg > out 2> err &
        watcher=$!
        sleep $wait
        part 2 > part.fdg
        until_ '[ "$t" = 2 ]' || fail "$mode: a change $wait s after the start is lost: $(cat err)"
        touch stop
        wait $watcher
        watcher=
    done
    rm -f state out err stop
    part 1 > part.fdg
    "$fledge" run --hot $flag w.fdg > out 2> err &
    watcher=$!
    until_ '[ "$t" = 1 ]'
    for wait in 0.05 0.15 0.3; do
        part 3 > part.fdg
        sleep $wait
        part 4 > part.fdg
        until_ '[ "$t" = 4 ]' || fail "$mode: a change $wait s after another one is lost: $(cat err)"
    done
    cp -p part.fdg before
    part 5 > part.fdg
    touch -r before part.fdg
    until_ '[ "$t" = 5 ]' || fail "$mode: a change with the size and time of the old file is lost: $(cat err)"
    part 6 > new
    touch -r before new
    mv new part.fdg
    until_ '[ "$t" = 6 ]' || fail "$mode: a file that took the place of the old one is not seen: $(cat err)"
    # a file that an editor empties, or writes in two parts, is taken when it is whole: no error, no restart
    lines=$(wc -l < err)
    : > part.fdg
    sleep 0.3
    part 7 > part.fdg
    until_ '[ "$t" = 7 ]'
    cp w.fdg whole
    : > w.fdg
    sleep 0.3
    sed 's/a-a/a-a+1/' whole > w.fdg
    sleep 0.5
    part 8 > part.fdg
    until_ '[ "$t" = 8 ] || [ "$t" = 9 ]'
    cp whole w.fdg
    sed -n "$((lines + 1)),\$p" err | grep -q '"restart"\|"rejected"' && fail "$mode: a half-written file was taken: $(cat err)"
    mv part.fdg away
    sleep 0.3
    part 10 > part.fdg
    until_ '[ "$t" = 10 ]' || fail "$mode: a file that was gone for a moment is not seen: $(cat err)"
    grep -q '"rejected"' err && fail "$mode: a file that was gone for a moment counts as missing: $(cat err)"
    touch stop
    wait $watcher
    watcher=
    # many reloads of a program that uses simd, whose file has an operator for each vector type (`fn +` many times):
    # each operator keeps its place, so no reload adds functions and the room for them lasts
    rm -f state out err stop
    part 1 > part.fdg
    printf 'use time\nuse simd\nuse part\n\nfn main() {\n\tvar rounds = 0\n\twhile !file_exists("stop") {\n\t\trounds += 1\n\t\tlet v = simd.f64x4(1.0, 2.0, 3.0, 4.0)+simd.f64x4(f64(part.step()))\n\t\twrite_file("state", $"{rounds} {int(v[1]-v[0])+part.step()}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
    FLEDGE_HOT_ROOM=2000 "$fledge" run --hot $flag w.fdg > out 2> err &
    watcher=$!
    until_ '[ "$t" = 2 ]'
    for n in $(seq 2 21); do
        part $n > part.fdg
        until_ "[ \"\$t\" = $((n + 1)) ]" || break
    done
    [ "$(grep -c '"hot":"reloaded","changed":\["step"\],"added":\[\],"removed":\[\]' err)" = 20 ] || fail "$mode: simd reloads: $(head -c 600 err)"
    touch stop
    wait $watcher
    watcher=
    # fledge watch --hot: a fix saved while the program with the error is still compiled starts a new run
    printf 'use big\n\nfn main() {\n\tprint(nosuch)\n\tprint(big.all(0))\n}\n' > e.fdg
    "$fledge" watch --hot $flag e.fdg > out 2> err &
    watcher=$!
    sleep 0.15
    sed 's/nosuch/"fixed"/' e.fdg > e2 && mv e2 e.fdg
    for _ in $(seq 100); do grep -q fixed out && break; sleep 0.1; done
    grep -q '^fixed' out || fail "$mode: a fix saved while an error is compiled is lost: $(cat out err)"
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
    # an edit that only adds or takes away `unchecked` (spec/numbers.md) is a change
    rm -f state out err stop
    printf 'use time\n\nfn step(n: int) -> long {\n\treturn n*65536\n}\n\nfn main() {\n\tvar rounds = 0\n\twhile !file_exists("stop") {\n\t\trounds += 1\n\t\twrite_file("state", $"{rounds} {step(65537)}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
    "$fledge" watch --hot $flag w.fdg > out 2> err &
    watcher=$!
    until_ '[ "$t" = 4295032832 ]'
    sed 's/return.*/return unchecked(n*65536)/' w.fdg > w2 && mv w2 w.fdg
    until_ '[ "$t" = 65536 ]'
    sed 's/return.*/return n*65536/' w.fdg > w2 && mv w2 w.fdg
    until_ '[ "$t" = 4295032832 ]'
    grep -q 'restart\|rejected' err && fail "$mode: unchecked: $(cat err)"
    touch stop
    logged '"exit":0' 3
    kill $watcher 2>/dev/null
    wait $watcher 2>/dev/null
    watcher=
    # no room left: the program goes on with the code it has, and says so at every change that does not fit
    for room in 2,256 4096,2; do
        [ $mode = interpret ] && [ $room = 4096,2 ] && continue # reloads are limited for machine code only
        rm -f state out err stop
        printf 'use time\n\nfn step() -> int {\n\tlet f: fn(int) -> int = x => x + 0\n\treturn f(0)\n}\n\nfn main() {\n\tvar rounds = 0\n\twhile !file_exists("stop") {\n\t\trounds += 1\n\t\twrite_file("state", $"{rounds} {step()}")\n\t\ttime.sleep(5)\n\t}\n}\n' > w.fdg
        FLEDGE_HOT_ROOM=$room "$fledge" watch --hot $flag w.fdg > out 2> err &
        watcher=$!
        until_ '[ "$t" = 0 ]'
        for n in 1 2; do
            sed "s/x + .*/x + $n/" w.fdg > w2 && mv w2 w.fdg
            until_ "[ \"\$t\" = $n ]"
        done
        for n in 3 4; do
            sed "s/x + .*/x + $n/" w.fdg > w2 && mv w2 w.fdg
            logged '{"hot":"full","reason":{"what":"program","name":"","why":"no room for more new ' $n
            r0=$r
            until_ "[ \$r -gt $((r0 + 3)) ]"
            [ "$t" = 2 ] || fail "$mode, room $room: step gives $t after the room was used up"
        done
        touch stop
        logged '"exit":0' 5
        kill $watcher 2>/dev/null
        wait $watcher 2>/dev/null
        watcher=
    done
done
# --- what running loops rely on to free memory (src/hot.rs): an edit that changes it starts the program again
edit() { # what the reason must say, body of `add` before, after
    { printf 'use time\n\nstruct Node {\n\tname: str\n}\n\nfn node(i: int) -> Node {\n\treturn Node { name: "node number "+str(i) }\n}\n\n'
      printf 'fn add(all: [Node], more: [Node], i: int) {\n\t%s\n}\n\n' "$2"
      printf 'fn main() {\n\tlet all = [node(0)]\n\tfor i in 1..2000 {\n\t\tlet more = [node(i)]\n\t\tlet waste = split("a b c "+str(i), " ")\n'
      printf '\t\tadd(all, more, i)\n\t\ttime.sleep(5)\n\t\tassert starts_with(all[len(all)-1].name, "node number ")&&len(waste)==4\n'
      printf '\t\tif i==3 { write_file("running", "") }\n\t}\n}\n'; } > e.fdg
    "$fledge" run --hot $flag e.fdg > out 2> err &
    watcher=$!
    for _ in $(seq 100); do [ -e running ] && break; sleep 0.1; done; rm -f running
    python3 - "$2" "$3" <<'PY'
import sys
s = open("e.fdg").read()
open("e.fdg", "w").write(s.replace("\t" + sys.argv[1] + "\n", "\t" + sys.argv[2] + "\n"))
PY
    wait $watcher; code=$?
    watcher=
    [ $code = ${exits:-75} ] && grep -qF "$1" err || fail "run --hot $flag, \`$2\` becomes \`$3\`: exit $code, $(head -c 600 err)"
}
for flag in "" --interpret; do
    edit 'now stores something into its arguments that was made earlier' 'push(all, Node { name: "node number "+str(i) })' 'push(all, all[0])'
    edit 'gives other values a second place than before' 'push(all, Node { name: "node number "+str(i) })' $'push(all, Node { name: "node number "+str(i) })\n\tall[0] = all[len(all)-1]'
    edit 'stores into other arguments than before' 'push(more, Node { name: "node number "+str(i) })' 'push(all, Node { name: "node number "+str(i) })'
done
# the same for what `filter` leaves out, and for function values in a struct
cat > base.fdg <<'F'
use time

struct Shot {
	pos: [int]
	left: int
	step: fn(int) -> int
}

struct Game {
	shots: [Shot]
}

fn moves(i: int) -> fn(int) -> int = x => x+1

fn step(g: Game, i: int) {
	push(g.shots, Shot { pos: [i], left: 4, step: moves(i) })
	for s in g.shots { s.left -= 1 }
	g.shots = filter(g.shots, s => s.left>0)
}

fn main() {
	let g = Game { shots: [] }
	for i in 0..2000 {
		step(g, i)
		time.sleep(5)
		assert all(g.shots, s => len(s.pos)==1&&s.step(1)==2)
		if i==3 { write_file("running", "") }
	}
}
F
change() { # what the reason must say, then pairs of what stands there before and after; $exits: the exit code if it is not 75
    cp base.fdg e.fdg
    "$fledge" run --hot $flag e.fdg > out 2> err &
    watcher=$!
    for _ in $(seq 100); do [ -e running ] && break; sleep 0.1; done; rm -f running
    python3 - "${@:2}" <<'PY'
import sys
s = open("e.fdg").read()
for a, b in zip(sys.argv[1::2], sys.argv[2::2]):
    assert s.count(a) == 1, a
    s = s.replace(a, b)
open("e.fdg", "w").write(s)
PY
    wait $watcher; code=$?
    watcher=
    [ $code = ${exits:-75} ] && grep -qF "$1" err || fail "run --hot $flag, \`$2\` becomes \`$3\`: exit $code, $(head -c 600 err)"
}
for flag in "" --interpret; do
    change 'gives an array a second name or place' 'for s in g.shots { s.left -= 1 }' $'let l = g.shots\n\tfor s in l { s.left -= 1 }'
    change 'captures values in a function value' 'x => x+1' 'x => x+i-i+1'
done
# and for a function that only read what the loop stores after the call
cat > base.fdg <<'F'
use time

struct Game {
	near: [int]
}

fn look(near: [int]) -> int {
	let n = 1
	return near[n-1]
}

fn frame(g: Game) -> int {
	let all = [[1, 2], [3]]
	return len(g.near)+len(all[0])
}

fn main() {
	let g = Game { near: [] }
	for i in 0..600 {
		let near = [i, i+1]
		assert look(near)==i
		g.near = near
		assert frame(g)==4
		time.sleep(5)
		if i==3 { write_file("running", "") }
	}
}
F
for flag in "" --interpret; do
    change 'may keep what it gets' 'let n = 1' $'let n = 1\n\tlet all = [near, near]'
    # no loop relies on that for the world itself
    exits=0 change '"hot":"reloaded"' '[[1, 2], [3]]' '[g.near, [3]]'
done
# also when the edit takes the function away that the loop calls: the running one goes on with what that calls
cat > base.fdg <<'F'
use time

struct Item { a: [int] }

struct Game { near: [Item], old: [Item] }

fn fix(a: [Item], old: [Item], i: int) {
	let n = 1
	old[0] = old[n]
	a[n] = Item { a: [i] }
}

fn mend(a: [Item], old: [Item], i: int) {
	fix(a, old, i)
}

fn make(old: [Item], i: int) -> [Item] {
	let a = [Item { a: [i] }, Item { a: [0] }]
	mend(a, old, i)
	return a
}

fn main() {
	let g = Game { near: [], old: [Item { a: [1] }, Item { a: [2] }] }
	for i in 0..600 {
		let near = make(g.old, i)
		g.near = near
		time.sleep(5)
		if i==3 { write_file("running", "") }
	}
}
F
for flag in "" --interpret; do
    change 'may keep what it gets' 'let n = 1' $'let n = 1\n\ta[0] = a[n]' 'fn mend(' 'fn other(' 'mend(a, old, i)' 'fix(a, old, i)' 'fn make(' 'fn another(' 'let near = make(g.old, i)' 'let near = [Item { a: [i] }]'
done
exit $bad
