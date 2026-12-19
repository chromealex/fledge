#!/bin/bash
# `v[i]` with an index that the compiler does not know: the lane, or the error of an array when there is none, in
# every mode, for reading and writing, of vectors and matrices. GPU code has no check.
# Usage: tests/lanes.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > a.fdg <<'E'
@compute(1)
fn gpu(@builtin(global_invocation_id) id: uvec3, out: [float], vs: [vec4]) {
	var v = vs[0]
	let i = int(id.x)
	v[i] = 2.0
	out[0] = v[i]
}

struct P {
	at: vec3
}

fn main() {
	let what = args()[0]
	let i = int(args()[1])
	var v = vec3(1.0, 2.0, 3.0)
	var n = ivec2(4, 5)
	var m = mat4(1.0)
	let p = P { at: vec3(6.0, 7.0, 8.0) }
	match what {
		"read" => print(v[i])
		"write" => {
			v[i] = 9.0
			print(v.x+v.y+v.z)
		}
		"add" => {
			v[i] += 9.0
			print(v.x+v.y+v.z)
		}
		"ints" => print(n[i])
		"column" => print(m[i].w)
		"set column" => {
			m[i] = vec4(5.0)
			print(m[0].x+m[1].x+m[2].x+m[3].x)
		}
		"field" => {
			p.at[i] = 0.0
			print(p.at.x+p.at.y+p.at.z)
		}
		_ => {
			var sum: f32 = 0.0
			for k in 0..3 {
				sum += v[k]
			}
			print(sum)
		}
	}
}
E
"$fledge" build a.fdg -o fast > log && "$fledge" build --release a.fdg -o release > log || fail "build: $(cat log)"
try() { # what, index, output or lanes and line of the error
    local want=$3 c
    [ -n "$4" ] && want="{\"ok\":false,\"runtime_error\":{\"code\":\"FDG1001\",\"message\":\"index $2 is out of range for length $3\",\"at\":\"$4\"}}"
    for c in "$fledge run a.fdg" "$fledge run --interpret a.fdg" ./fast ./release; do
        out=$($c "$1" "$2" 2>&1)
        [ "$out" = "$want" ] || fail "$c: $1 $2: want $want, got $out"
    done
}
try read 0 1.0; try read 2 3.0; try read 3 3 21; try read -1 3 21
try write 1 13.0; try write 3 3 23; try write 7 3 23
try add 2 15.0; try add 3 3 27
try ints 1 5; try ints 2 2 30
try column 3 1.0; try column 4 4 31
try "set column" 1 6.0; try "set column" -1 4 33
try field 2 13.0; try field 3 3 37
try loop 0 6.0
for t in msl wgsl; do
    "$fledge" shader a.fdg --target $t > out 2>&1 || fail "shader $t: $(head -c 300 out)"
    grep -q 'v\[i\] = ' out || fail "shader $t: the index is not plain: $(grep -n '\[i\]' out)"
done

# calls in the place of `+=` run once
cat > two.fdg <<'E'
struct P {
	v: vec3
	m: mat2
}

fn side(i: int) -> int {
	print($"side {i}")
	return i
}

fn main() {
	var v = vec3(1.0, 2.0, 3.0)
	var m = mat2(1.0)
	let ps = [P { v, m }]
	let vs = [v]
	print("lane")
	v[side(1)] += 5.0
	print("column")
	m[side(1)] += vec2(1.0)
	print("item lane")
	vs[side(0)].x += 1.0
	print("item lanes")
	vs[side(0)].xy += vec2(1.0)
	print("item")
	vs[side(0)] += vec3(1.0)
	print("field")
	ps[side(0)].v += vec3(1.0)
	print("field lane")
	ps[side(0)].v[side(2)] += 1.0
	print(vs[0].x+vs[0].y*10.0)
	print(ps[0].v.x+ps[0].v.z*10.0)
}
E
"$fledge" build two.fdg -o two > log && "$fledge" build --release two.fdg -o two_r > log || fail "build two: $(cat log)"
for c in "$fledge run two.fdg" "$fledge run --interpret two.fdg" ./two ./two_r; do
    out=$($c 2>&1 | tr '\n' ';')
    [ "$out" = "lane;side 1;column;side 1;item lane;side 0;item lanes;side 0;item;side 0;field;side 0;field lane;side 0;side 2;44.0;52.0;" ] || fail "$c: calls in the place of +=: $out"
done
# the same for arrays, maps and fields
cat > once.fdg <<'E'
struct P {
	n: int
	xs: [int]
}

value struct V {
	n: int
	m: f64
}

fn side(i: int) -> int {
	print($"side {i}")
	return i
}

fn pick(ps: [P]) -> P {
	print("pick")
	return ps[0]
}

fn main() {
	let a = [1, 2]
	let s: [u8] = [1, 2]
	let f: [f32] = [1.0, 2.0]
	let g = [[1, 2], [3, 4]]
	let m = {1: 5}
	let t = {"k1": "a"}
	let ps = [P { n: 1, xs: [1, 2] }]
	let vs = [V { n: 1, m: 2.0 }]
	let words = ["a", "b"]
	print("array")
	a[side(1)] += 5
	print("bytes")
	s[side(1)] += 5
	print("floats")
	f[side(1)] *= 2.0
	print("grid")
	g[side(1)][side(0)] -= 1
	print("map")
	m[side(1)] += 5
	print("str map")
	t["k"+str(side(1))] += "b"
	print("strs")
	words[side(0)] += "x"
	print("field")
	ps[side(0)].n += 5
	print("field of a call")
	pick(ps).n += 5
	print("array in a field")
	ps[side(0)].xs[side(1)] <<= 1
	print("value struct")
	vs[side(0)].n += 5
	print("plus plus")
	a[side(0)]++
	print($"{a[0]} {a[1]} {s[1]} {f[1]} {g[1][0]} {m[1]} {t["k1"]} {words[0]} {ps[0].n} {ps[0].xs[1]} {vs[0].n}")
}
E
"$fledge" build once.fdg -o once > log && "$fledge" build --release once.fdg -o once_r > log || fail "build once: $(cat log)"
want="array;side 1;bytes;side 1;floats;side 1;grid;side 1;side 0;map;side 1;str map;side 1;strs;side 0;field;side 0;field of a call;pick;\
array in a field;side 0;side 1;value struct;side 0;plus plus;side 0;2 7 7 4.0 2 10 ab ax 11 4 6;"
for c in "$fledge run once.fdg" "$fledge run --interpret once.fdg" ./once ./once_r; do
    out=$($c 2>&1 | tr '\n' ';')
    [ "$out" = "$want" ] || fail "$c: calls in the place of +=: $out"
done
[ $bad = 0 ] && echo "lane tests passed"
exit $bad
