#!/bin/bash
# `build --release --wide`: loops get a second copy for AVX2 on x86-64. A program gives the same output without --wide,
# with it, and with the plain copies (FLEDGE_NO_ASM=1), as one unit and as several; functions that hand vectors of
# 32 bytes to others keep one copy, as C passes those in other registers with AVX2.
here=$(realpath "$(dirname "$0")")
fledge=${1:-$here/../target/release/fledge}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL wide: $*"; bad=1; }
cat > "$dir/t.fdg" <<'FDG'
use simd

fn mix(a, b, out: [int]) {
	for i in 0..len(out) {
		let x = a[i]
		let y = b[i]
		out[i] = unchecked(x*y+(x>>3)-min(x, y))
	}
}

fn scaled(a, b: [f32], by: f32) -> f32 {
	for i in 0..len(b) {
		let x = a[i]
		b[i] = x*by+0.1
	}
	var most: f32 = 0.0
	for x in b { most = max(most, x) }
	return most
}

fn count(a: [int], from: int) -> long {
	var n = 0
	for i in from..len(a) { if a[i]%3==0 { n += 1 } }
	return n+(from>0 ? count(a, from/2) : long(0))
}

fn lanes(v: simd.f64x4, a: [f64], n: int) -> f64 {
	var s = 0.0
	for i in 0..n {
		let x = a[i]
		a[i] = x*0.5+0.25
	}
	for i in 0..n { s += a[i] }
	return s+sum(v)
}

fn both(a: [f64]) -> f64 {
	for i in 0..len(a) {
		let x = a[i]
		a[i] = x+1.0/3.0
	}
	return lanes(simd.f64x4_load(a, 1), a, len(a))
}

fn main() {
	let a = map(range(0, 1003), i => i*7919%1009-500)
	let b = map(range(0, 1003), i => i*104729%997-300)
	let out = array(1003, 0)
	mix(a, b, out)
	print(sum(out))
	let f = map(a, x => f32(x)/7.0)
	let g = array(1003, f32(0.0))
	print(scaled(f, g, 1.7))
	print(sum(map(g, x => f64(x))))
	print(count(out, 900))
	print(both(map(a, x => f64(x)/3.0)))
}
FDG
want=$("$fledge" run "$dir/t.fdg") || fail "run"
"$fledge" build --release "$dir/t.fdg" -o "$dir/plain" > /dev/null || fail "build"
"$fledge" build --release --wide --emit-c "$dir/w.c" "$dir/t.fdg" -o "$dir/wide" > /dev/null || fail "build --wide"
[ "$("$dir/plain")" = "$want" ] || fail "a release build differs"
[ "$("$dir/wide")" = "$want" ] || fail "--wide differs"
[ "$(FLEDGE_NO_ASM=1 "$dir/wide")" = "$want" ] || fail "--wide with FLEDGE_NO_ASM=1 differs"
for f in mix scaled; do grep -q "avx2.*f_${f}__w(" "$dir/w.c" || fail "$f has no second copy"; done
for f in lanes both; do ! grep -q "f_${f}__w(" "$dir/w.c" || fail "$f passes vectors of 32 bytes and has a second copy"; done
cc -O2 -w "$dir/w.c" -o "$dir/c" -lm -pthread || fail "the C of --emit-c does not build"
[ "$("$dir/c")" = "$want" ] || fail "the C of --emit-c differs"
"$fledge" build --wide "$dir/t.fdg" -o "$dir/x" > /dev/null 2>&1 && fail "--wide without --release is taken"
"$fledge" build --release --native --wide "$dir/t.fdg" -o "$dir/x" > /dev/null 2>&1 && fail "--wide with --native is taken"
# a library
printf '@export fn wide_sum(a, b: [int]) {\n\tfor i in 0..len(a) {\n\t\tlet x = b[i]\n\t\ta[i] = unchecked(x*3+1)\n\t}\n}\n' > "$dir/l.fdg"
"$fledge" build --release --wide --lib static "$dir/l.fdg" -o "$dir/libl.a" > /dev/null || fail "build --lib --wide"
[ $bad = 0 ] && echo "wide: ok"
exit $bad
