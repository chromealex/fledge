#!/bin/bash
# Places of the fields of value enums and structs: the same for the compiler, the runtime and C. Random types in
# every mode (tests/value_layouts.py), values held by a handler of http, and optionals given to and from a C host.
# Usage: tests/value_layouts.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
python3 "$here/value_layouts.py" "$fledge" "$dir/random" 6 > "$dir/log" 2>&1 || fail "$(head -c 2000 "$dir/log")"
cd "$dir" || exit 1

# the handler runs on other threads and holds a struct with a bool? and an enum
cat > web.fdg <<'P'
use http

enum Mode {
	Off
	On(bool)
	Level(u8)
}

struct Rule {
	n: int
	o: bool?
	k: u8
	m: Mode
	z: bool
}

fn text(r: Rule) -> str {
	let m = match r.m {
		Off => "off"
		On(b) => str(b)
		Level(l) => str(l)
	}
	return $"{r.n} {r.o??false} {r.k} {m} {r.z}"
}

fn ask() -> str! {
	let rules = [Rule { n: 1, o: true, k: 7, m: On(true), z: true }, Rule { n: 2, o: none, k: 9, m: Level(200), z: true }]
	let one = rules[1]
	let s = http.start(0, req => http.Response { status: 200, headers: {}, body: text(rules[0])+"|"+text(one) })?
	let body = http.get($"http://127.0.0.1:{s.port}/")?.body
	http.stop(s)
	return body
}

fn main() {
	print(ask()??"failed")
}
P
want="1 true 7 true true|2 false 9 200 true"
for mode in run; do # the interpreter cannot give a handler to C (FDG0000)
    out=$("$fledge" $mode web.fdg 2>&1 | tr -d '\r')
    [ "$out" = "$want" ] || fail "http, $mode: ${out:0:800}"
done
for mode in "" --release -g; do
    "$fledge" build $mode web.fdg -o web.exe > log 2>&1 || { fail "http, build $mode: $(head -c 800 log)"; continue; }
    out=$(./web.exe 2>&1 | tr -d '\r')
    [ "$out" = "$want" ] || fail "http, build $mode: ${out:0:800}"
done

# optionals and structs of small fields, to and from C
cat > opt.fdg <<'P'
@c struct Small {
	k: u8
	id: int
	b: bool
	w: i16
}

struct Sorted {
	k: u8
	x: f64
	b: bool
	w: i16
	id: int
}

struct Held {
	n: int
	o: bool?
	s: Small?
	k: u8
}

fn hold(o: bool?, s: Small?) -> Held {
	return Held { n: 1, o: o, s: s, k: 9 }
}

@export fn flip(b: bool?) -> bool? {
	let h = wait(spawn hold(b, none))
	if h.k!=9 { return none }
	if let x = h.o { return !x }
	return none
}

@export fn following(s: Small?) -> Small? {
	let h = wait(spawn hold(true, s))
	if h.k!=9 { return none }
	if let x = h.s { return Small { k: x.k+1, id: x.id+1, b: !x.b, w: x.w-1 } }
	return none
}

@export fn turn(s: Sorted) -> Sorted {
	return Sorted { k: s.k+1, x: s.x*2.0, b: !s.b, w: s.w-1, id: s.id+1 }
}

@export fn total(xs: [Small], ys: [Sorted]) -> long {
	var t = long(0)
	for x in xs { t += long(x.k)+long(x.id)+long(x.w) }
	for y in ys { t += long(y.k)+long(y.id)+long(y.w)+long(y.x) }
	return t
}
P
cat > host.c <<'P'
#include <stdio.h>
#include "opt.h"
int main(void) {
    bool in = true, b = true;
    int32_t r = flip(&in, &b);
    printf("%d %d\n", r, b);
    printf("%d\n", flip(NULL, &b));
    Small s = {7, 100000, true, -300}, o;
    r = following(&s, &o);
    printf("%d %d %d %d %d\n", r, o.k, o.id, o.b, o.w);
    printf("%d\n", following(NULL, &o));
    Sorted q = {.k = 1, .x = 1.5, .b = false, .w = 5, .id = 70000};
    q = turn(q);
    printf("%d %g %d %d %d\n", q.k, q.x, q.b, q.w, q.id);
    Small ss[2] = {{1, 2, true, 3}, {4, 5, false, 6}};
    Sorted qs[2] = {q, q};
    printf("%lld\n", (long long)total((fl_arr_Small){ss, 2}, (fl_arr_Sorted){qs, 2}));
    return 0;
}
P
printf '0 0\n1\n0 8 100001 0 -301\n1\n2 3 1 4 70001\n140041\n' > want
for kind in --release ""; do
    "$fledge" build $kind --lib static opt.fdg -o libopt.a > log 2>&1 || { fail "library $kind: $(head -c 1200 log)"; continue; }
    link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' log)
    ${CC:-cc} -O1 -Wall host.c libopt.a $link -pthread -o host.exe > log 2>&1 || { fail "C host $kind: $(head -c 1200 log)"; continue; }
    ./host.exe 2>&1 | tr -d '\r' > out
    cmp -s want out || fail "C host $kind: $(diff want out | head -c 600)"
done
exit $bad
