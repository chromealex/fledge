#!/bin/bash
# An index or slice that is out of range in every run that gets to it is a compile error, FDG0030 (src/bounds.rs):
# the place, the index, the length and the line it comes from. What may be in range, and code that never runs, is
# never reported: such programs compile and behave as before.
# Usage: tests/out_of_range.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
n=0
fail() { echo "FAIL $*"; bad=1; }
head='struct Box {
	xs: [int]
	n: int
}

enum E {
	A
	B([int])
}

var all: [int] = []

fn fill(xs: [int], n: int) {
	for i in 0..n {
		push(xs, i)
	}
}

fn cut(xs: [int]) {
	pop(xs)
}

fn load(n: int) -> [int] {
	let xs: [int] = []
	fill(xs, n)
	return xs
}
'
lines=$(printf '%s\n' "$head" | wc -l)
# body of f(s: str, xs: [int], k: int), the line in it, message: f is not even called
wrong() {
    n=$((n + 1))
    printf '%s\nfn f(s: str, xs: [int], k: int) {\n%s\n}\n\nfn main() {\n\tprint(1)\n}\n' "$head" "$1" > r.fdg
    local out at=$((lines + 1 + $2)) want
    want=$(sed "s/@\([0-9]*\)/$lines+1+\1/" <<<"$3")
    case $want in *"$lines+1+"*) want=${want%%"$lines+1+"*}$((lines + 1 + $(sed "s/.*$lines+1+\([0-9]*\).*/\1/" <<<"$want")))${want##*"$lines+1+"[0-9]} ;; esac
    out=$("$fledge" check r.fdg)
    case $out in *"\"code\":\"FDG0030\",\"message\":\"always out of range: $want\",\"at\":\"$at:"*) ;; *) fail "want $at: $want for:
$1
$out" ;; esac
}
# body of main, output
right() {
    n=$((n + 1))
    printf '%s\nfn main() {\n%s\n}\n' "$head" "$1" > s.fdg
    local out m
    out=$("$fledge" check s.fdg)
    case $out in '{"ok":true'*) ;; *) fail "check of:
$1
$out"; return ;; esac
    for m in "" --interpret; do
        out=$("$fledge" run $m s.fdg 2>&1)
        [ "$out" = "$2" ] || fail "run $m of:
$1
got $out"
    done
}
# whole programs that run: the lists change in a lock, and before the inline function is called. `check` once looked at
# these before locks and inline functions were lowered, and refused them
program() {
    n=$((n + 1))
    cat > o.fdg
    local out m
    out=$("$fledge" check o.fdg)
    [ "$out" = '{"ok":true}' ] || fail "check of $1: $out"
    for m in "" --interpret; do
        out=$("$fledge" run $m o.fdg 2>&1 | tr '\n' ' ')
        [ "$out" = "$2" ] || fail "run $m of $1: $out"
    done
}
program lock_field '4 4 ' <<'E'
struct Box {
	n: int
	xs: [int]
}

fn fill(b: Box, m: mutex[int]) {
	lock m as s {
		b.xs = [1, 2, 3, 4]
		b.n = 4
	}
}

fn need(n: int) -> int requires n > 0 {
	return n
}

fn main() {
	let m = mutex(0)
	let b = Box { n: 0, xs: [] }
	b.xs = []
	fill(b, m)
	print(b.xs[3])
	print(need(b.n))
}
E
program lock_push '2 ' <<'E'
fn fill(xs: [int], m: mutex[int]) {
	lock m as s {
		push(xs, 1)
		push(xs, 2)
	}
}

fn last(m: mutex[int]) -> int {
	let xs: [int] = []
	fill(xs, m)
	return xs[1]
}

fn main() {
	print(last(mutex(0)))
}
E
program later_call '8 ' <<'E'
fn main() {
	let xs: [int] = []
	let f: fn(int) -> int = i => xs[0]+i
	push(xs, 7)
	print(f(1))
}
E

T=$'\t'

# lengths from conditions
wrong '	let f = split(s, ",")
	for i in 0..9 {
		if len(f) != 3 {
			continue
		}
		print(f[3])
	}' 6 'the index is 3 here, but `f` has length 3 (line @3)'
wrong '	if len(xs) == 0 {
		print(xs[0])
	}' 2 'the index is 0 here, but `xs` has length 0 (line @1)'
wrong '	if len(xs) > 4 {
		return
	}
	print(xs[4])' 4 'the index is 4 here, but `xs` has length 4 at most (line @1)'
wrong '	assert len(s) == 2
	print(s[2])' 2 'the index is 2 here, but `s` has length 2 (line @1)'
wrong '	if k >= len(xs) {
		print(xs[k])
	}' 2 'the index is never below the length of `xs`'
wrong '	print(xs[len(xs)])' 1 'the index is never below the length of `xs`'
wrong '	if k < 0 && xs[k] > 0 {
		print(1)
	}' 1 'the index is -1 or less here, and indexes start at 0'
wrong '	for i in len(xs)..len(xs)+k {
		print(xs[i])
	}' 2 'the index is never below the length of `xs`'
# arrays made here
wrong '	print([1, 2][2])' 1 'the index is 2 here, but the array has length 2'
wrong '	let e: [int] = []
	print(e[0])' 2 'the index is 0 here, but `e` has length 0 (line @1)'
wrong '	let a = array(4, 0)
	a[4] = k' 2 'the index is 4 here, but `a` has length 4 (line @1)'
wrong '	let a = [1, 2]
	push(a, 3)
	print(a[0])
	print(a[3])' 4 'the index is 3 here, but `a` has length 3 (line @2)'
wrong '	let a = [1]
	let b = a
	pop(b)
	print(a[0])' 4 'the index is 0 here, but `a` has length 0 (line @3)'
wrong '	let b = Box { xs: [1, 2], n: 2 }
	print(b.xs[b.n])' 2 'the index is 2 here, but `b.xs` has length 2 (line @1)'
wrong '	print(xs[-1])' 1 'the index is -1 here, and indexes start at 0'
wrong '	print("abc"[3])' 1 'the index is 3 here, but the str has length 3'
wrong '	let a = [1, 2, 3]
	var i = 3
	while k > i {
		print(a[i])
		i += 1
	}' 4 'the index is 3 or more here, but `a` has length 3 (line @1)'
# vectors
wrong '	let v = vec3(1.0, 2.0, 3.0)
	print(v[3])' 2 'the index is 3 here, but `v` has 3 lanes, 0 to 2'
wrong '	let v = vec2(1.0, 2.0)
	if k > 1 {
		print(v[k])
	}' 3 'the index is 2 or more here, but `v` has 2 lanes, 0 to 1'
wrong '	var v = vec3(1.0, 2.0, 3.0)
	v[5] = 2.0
	print(v.x)' 2 'the index is 5 here, but `v` has 3 lanes, 0 to 2'
wrong '	var v = vec3(1.0, 2.0, 3.0)
	if k == 3 {
		v[k] += 2.0
	}
	print(v.x)' 3 'the index is 3 here, but `v` has 3 lanes, 0 to 2'
# slices
wrong '	if len(s) == 3 {
		print(s[1..4])
	}' 2 'the slice ends at 4 here, but `s` has length 3 (line @1)'
wrong '	print(len(xs[3..2]))' 1 'the slice starts at 3 here, behind its end at 2'
wrong '	if len(xs) < 2 {
		print(len(xs[2..]))
	}' 2 'the slice starts at 2 here, but `xs` has length 1 at most (line @1)'

# it may be in range
right '	let xs = load(3)
	print(xs[2])' 2
right '	let xs: [int] = []
	fill(xs, 2)
	print(xs[1])' 1
right '	let xs: [int] = []
	let b = Box { xs, n: 0 }
	fill(b.xs, 2)
	print(xs[1])' 1
right '	let xs: [int] = []
	let e = E.B(xs)
	match e {
		E.B(y) => push(y, 4)
		_ => print(0)
	}
	print(xs[0])' 4
right '	let xs: [int] = []
	let grid = [xs]
	push(grid[0], 4)
	print(xs[0])' 4
right '	let xs: [int] = []
	let g: fn(int) -> int = x => more(xs, x)
	print(g(7))
	print(xs[0])
}

fn more(xs: [int], x: int) -> int {
	push(xs, x)
	return len(xs)' '1
7'
right '	let xs: [int] = []
	if len(xs) == 0 && more(xs, 5) == 1 && xs[0] == 5 {
		print(1)
	}
}

fn more(xs: [int], x: int) -> int {
	push(xs, x)
	return len(xs)' 1
right '	let xs: [int] = []
	for i in 0..3 {
		if i > 0 {
			print(xs[i-1])
		}
		push(xs, i*2)
	}' '0
2'
right '	let xs: [int] = []
	var i = 0
	while i < 5 {
		if len(xs) > 2 {
			print(xs[2])
			break
		}
		push(xs, i)
		i += 1
	}
	print(xs[0])' '2
0'
right '	var xs = [1]
	for i in 0..2 {
		if i == 1 {
			print(xs[1])
		}
		xs = [4, 5]
	}' 5
right '	assert len(all) == 0
	add_global()
	print(all[0])
}

fn add_global() {
	push(all, 9)' 9
right '	let xs = [1, 2]
	var i = 2
	while i > 0 {
		i -= 1
		print(xs[i])
	}' '2
1'
right '	let a = [3, 4]
	let b = map([0, 1], i => a[i])
	print(b[1])' 4
right '	let a: [int] = []
	let b = map([5, 6], x => more(a, x))
	print(a[1]+b[0])
}

fn more(xs: [int], x: int) -> int {
	push(xs, x)
	return len(xs)' 7
right '	var big = 9223372036854775807
	big += 1
	if big < 0 {
		big = 0
	}
	print([7][big])' 7
right '	let words = split("a,b", ",")
	print(len(words[1]))
	let t = "xyz"[1..]
	print(t[1])' '1
122'
right '	let v = vec3(1.0, 2.0, 3.0)
	var s = 0.0
	for i in 0..3 {
		s += f64(v[i])
	}
	print(s)' 6.0
right '	let m = {3: 4}
	print(m[3])
	let e: [int] = []
	print(len(e[0..0]))' '4
0'
# code that never runs
right '	let a = [1, 2]
	if len(a) > 2 {
		print(a[2])
	}
	print(a[1])' 2
right '	let e: [int] = []
	for x in e {
		print(e[x])
	}
	for i in 0..len(e) {
		print(e[i])
	}
	print(1)' 1
right '	let n = 2
	if n > 3 {
		print([1][5])
	}
	print(n)' 2
right '	let a = [1]
	if len(a) == 1 || a[3] == 2 {
		print(1)
	}' 1

# a generic function: only when all copies are wrong
printf 'fn at[T](a: [T], n: int) -> T {\n\tif n == 0 {\n\t\treturn a[len(a)]\n\t}\n\treturn a[0]\n}\nfn main() {\n\tprint(at([1], 1))\n\tprint(at(["a"], 1))\n}\n' > g.fdg
case $("$fledge" check g.fdg) in *FDG0030*'"at":"3:'*) ;; *) fail "generic function: $("$fledge" check g.fdg)" ;; esac
[ "$("$fledge" check g.fdg | grep -o FDG0030 | wc -l | tr -d ' ')" = 1 ] || fail "generic function reported twice"
# several at once; the line of another file is its own
mkdir m
printf 'fn h(xs: [int]) -> int {\n\tlet a = [1, 2]\n\tif len(xs) < 2 {\n\t\treturn xs[1]\n\t}\n\treturn a[2]\n}\n' > m/lib.fdg
printf 'use lib\n\nfn main() {\n\tprint(lib.h([1, 2, 3]))\n}\n' > m/main.fdg
out=$("$fledge" check m/main.fdg)
case $out in *'`xs` has length 1 at most (line 3)'*'`a` has length 2 (line 2)'*) ;; *) fail "two files: $out" ;; esac
for cmd in run "run --interpret" "build -o e" "build --release -o e"; do
    case $("$fledge" $cmd g.fdg 2>&1) in *FDG0030*) ;; *) fail "$cmd does not report" ;; esac
done
# a test may show the run-time error
printf 'test "t" {\n\tlet a = [1]\n\tprint(a[1])\n}\n' > t.fdg
case $("$fledge" check t.fdg) in '{"ok":true'*) ;; *) fail "check of a test" ;; esac
case $("$fledge" test t.fdg) in *FDG1001*) ;; *) fail "test" ;; esac
# a copy of a value struct changes alone
printf 'value struct V {\n\tn: int\n}\n\nfn main() {\n\tlet xs = [7, 8]\n\tvar a = V { n: 1 }\n\tvar b = a\n\tb.n = 5\n\tprint(xs[a.n])\n\tif a.n == 1 && b.n == 5 {\n\t\tb = a\n\t\ta.n = 2\n\t\tprint(xs[b.n]+a.n)\n\t}\n}\n' > v.fdg
[ "$("$fledge" run v.fdg 2>&1)" = "$(printf '8\n10')" ] || fail "value struct: $("$fledge" run v.fdg 2>&1)"
# threads: another one may change the array
printf 'fn add(xs: [int]) -> int {\n\tpush(xs, 1)\n\treturn 0\n}\nfn main() {\n\tlet t = spawn add([1])\n\tlet xs: [int] = []\n\tprint(wait(t))\n\tif len(xs) > 0 {\n\t\tprint(xs[0])\n\t}\n}\n' > h.fdg
[ "$("$fledge" run h.fdg 2>&1)" = 0 ] || fail "threads: $("$fledge" run h.fdg 2>&1)"

# shaders: an array of a fixed length in a buffer, and that of a @uniform(n)
shader() {
    n=$((n + 1))
    printf 'struct P {\n\tplanes: [vec4; 6]\n}\n\n@compute(8)\nfn k(@builtin(global_invocation_id) id: uvec3, p: P, @uniform(4) xs: [vec4], out: [vec4]) {\n\tout[0] = %s\n}\n' "$1" > sh.fdg
    out=$("$fledge" check sh.fdg)
    case $out in *"$2"*) ;; *) fail "shader $1: $out" ;; esac
}
shader 'p.planes[5]+xs[3]' '{"ok":true}'
shader 'p.planes[int(id.x)]+xs[int(id.y)]' '{"ok":true}'
shader 'p.planes[6]' 'always out of range: the index is 6 here, but `p.planes` has length 6'
shader 'xs[4]' 'always out of range: the index is 4 here, but `xs` has length 4'

[ $bad = 0 ] && echo "out of range: $n cases passed"
exit $bad
