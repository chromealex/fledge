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
			var sum = 0.0f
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
try "set column" 1 7.0; try "set column" -1 4 33
try field 2 13.0; try field 3 3 37
try loop 0 6.0
for t in msl wgsl; do
    "$fledge" shader a.fdg --target $t > out 2>&1 || fail "shader $t: $(head -c 300 out)"
    grep -q 'v\[i\] = ' out || fail "shader $t: the index is not plain: $(grep -n '\[i\]' out)"
done
[ $bad = 0 ] && echo "lane tests passed"
exit $bad
