#!/bin/bash
# FDG2006 (src/bounds.rs): the last round of `for i in a..b` goes past the end of an array or str. A warning: the
# program still runs. Silent when a round may be left early, when the place is not reached in every round, and when
# the length may have changed, also through another name.
# Usage: tests/last_round.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
n=0
fail() { echo "FAIL $*"; bad=1; }
head='struct Box {
	xs: [int]
}

fn grow(xs: [int]) {
	push(xs, 1)
}

fn look(xs: [int], i: int) -> int {
	return i
}

fn must(b: bool) {
	assert b
}

fn may_exit(n: int) {
	if n == 1000 {
		exit(3)
	}
}
'
lines=$(printf '%s\n' "$head" | wc -l)
check() {
    n=$((n + 1))
    printf '%s\nfn f(a: [int], s: str, box: Box, k: int) -> int {\n\tvar t = 0\n%s\n\treturn t\n}\n\nfn main() {\n}\n' "$head" "$1" > w.fdg
    out=$("$fledge" check w.fdg)
    case $out in '{"ok":true'*) ;; *) fail "does not compile: $1
$out" ;; esac
}
# body, line in it, part of the message
warns() {
    check "$1"
    case $out in *'"code":"FDG2006","message":"the last round of the loop goes past the end of '"$3"*"\"at\":\"$((lines + 2 + $2)):"*) ;; *) fail "want $2: $3 for:
$1
$out" ;; esac
    [ "$(grep -o FDG2006 <<<"$out" | wc -l | tr -d ' ')" = 1 ] || fail "reported more than once: $1"
}
silent() {
    check "$1"
    case $out in *FDG2006*) fail "reported: $1
$out" ;; esac
}

warns '	for i in 0..len(a) {
		t += a[i+1]-a[i]
	}' 2 '`a`: the index is then at its length. End the loop (line '"$((lines + 3))"') earlier'
warns '	for i in 0..len(a) {
		t += a[i+2]
	}' 2 '`a`: the index is then at its length plus 1.'
warns '	for i in 0..len(a)+1 {
		t += a[i]
	}' 2 '`a`: the index is then at its length.'
warns '	for i in 1..len(a)+1 {
		t += a[i]
	}' 2 '`a`'
warns '	for i in 0..len(s) {
		if s[i] == s[i+1] {
			t += 1
		}
	}' 2 '`s`'
warns '	let n = len(box.xs)
	for i in 0..n {
		t += box.xs[i+1]
	}' 3 '`box.xs`'
warns '	for r in 0..len(a) {
		for i in 0..len(a) {
			if a[i] > a[i+1] {
				a[i] = a[i+1]
			}
		}
	}' 3 '`a`'
warns '	for i in 0..len(a) {
		a[i+1] = k
	}' 2 '`a`'
warns '	for i in 0..len(a) {
		t += len(a[i..i+2])
	}' 2 '`a`: the slice ends then at its length plus 1.'
warns '	let x = [1, 2, 3]
	let y = [1, 2]
	for i in 0..len(x) {
		t += x[i]*y[i]
	}' 4 '`y`: the index is then at its length.'
warns '	for i in 0..len(a) {
		if k > 2 {
			t += 1
		}
		let u = look(a, i)
		t += a[i+1]+u
	}' 6 '`a`'

# limits (spec/codes.md): mistakes that are not found
silent '	for i in 0..len(a) {
		if k > 2 {
			t += a[i+1]
		}
	}'
silent '	var i = 0
	while i <= len(a) {
		t += a[i]
		i += 1
	}'

# whole programs with a planted mistake, written before the rule was: 10 of 12 are found (the line, 0 = not found).
# The other two are the limits above
planted() {
    n=$((n + 1))
    cat > p.fdg
    out=$("$fledge" check p.fdg)
    got=$(grep -o '"code":"FDG2006"[^}]*"source"' <<<"$out" | grep -oE '"at":"[0-9]+' | grep -oE '[0-9]+')
    case $out in '{"ok":true'*) [ "${got:-0}" = "$2" ] ;; *) false ;; esac || fail "planted $1: want line $2: $out"
}
planted field 5 <<'E'
struct T { xs: [int] }
fn main() {
	let t = T { xs: [1, 5, 2] }
	for i in 0..len(t.xs) {
		print(t.xs[i+1]-t.xs[i])
	}
}
E
planted str 5 <<'E'
fn main() {
	let s = "aabb"
	var n = 0
	for i in 0..len(s) {
		if s[i]==s[i+1] {
			n += 1
		}
	}
	print(n)
}
E
planted let 5 <<'E'
fn main() {
	let t = [1.0, 2.5, 4.0]
	var area = 0.0
	for i in 0..len(t) {
		let w = t[i+1]-t[i]
		area += w*t[i]
	}
	print(area)
}
E
planted inclusive 4 <<'E'
fn main() {
	let t = ["a", "b"]
	for i in 0..len(t)+1 {
		print(t[i])
	}
}
E
planted one_based 4 <<'E'
fn main() {
	let t = ["a", "b"]
	for i in 1..len(t)+1 {
		print(str(i)+" "+t[i])
	}
}
E
planted bubble 5 <<'E'
fn main() {
	let a = [3, 1, 2]
	for k in 0..len(a) {
		for i in 0..len(a) {
			if a[i]>a[i+1] {
				let x = a[i]
				a[i] = a[i+1]
				a[i+1] = x
			}
		}
	}
	print(a[0])
}
E
planted behind_if 0 <<'E'
fn main() {
	let a = [1, 2, 3]
	var n = 0
	for i in 0..len(a) {
		if a[i]>0 {
			n += a[i+1]
		}
	}
	print(n)
}
E
planted while 0 <<'E'
fn main() {
	let a = [1, 2, 3]
	var i = 0
	var n = 0
	while i<=len(a) {
		n += a[i]
		i += 1
	}
	print(n)
}
E
planted count_var 6 <<'E'
fn main() {
	let a = [1, 2, 3]
	let n = len(a)
	var s = 0
	for i in 0..n {
		s += a[i+1]
	}
	print(s)
}
E
planted other_list 6 <<'E'
fn main() {
	let a = [1, 2, 3]
	let b = [1, 2]
	var s = 0
	for i in 0..len(a) {
		s += a[i]*b[i]
	}
	print(s)
}
E
planted loop_to_len 5 <<'E'
fn main() {
	let xs = [4, 5, 6]
	var n = 0
	for i in 0..len(xs)+1 {
		n += xs[i]
	}
	print(n)
}
E
planted next 4 <<'E'
fn rises(xs: [int]) -> int {
	var n = 0
	for i in 0..len(xs) {
		if xs[i+1]>xs[i] {
			n += 1
		}
	}
	return n
}
fn main() {
	print(rises([1, 3, 2]))
}
E

# the last round is fine
silent '	for i in 0..len(a)-1 {
		t += a[i+1]-a[i]
	}'
silent '	for i in 0..len(a)-1 {
		t += len(a[i..i+2])
	}'
silent '	for i in 0..len(a) {
		t += a[i]+len(a[i..i+1])
	}'
silent '	for i in 1..len(a) {
		t += a[i-1]
	}'
silent '	for i in 0..k {
		t += a[i+1]
	}'
# not in every round
silent '	for i in 0..len(a) {
		if i+1 < len(a) {
			t += a[i+1]
		}
	}'
silent '	for i in 0..len(a) {
		if i+1 < len(a) && a[i+1] > 0 {
			t += 1
		}
	}'
silent '	for i in 0..len(a) {
		if i == len(a)-1 || a[i+1] > 0 {
			t += 1
		}
	}'
silent '	for i in 0..len(a) {
		if a[i] == k {
			t += a[i+1]
		}
	}'
silent '	for i in 0..len(a) {
		match a[i] {
			1 => t += a[i+1]
			_ => t += 1
		}
	}'
silent '	for i in 0..len(a) {
		for j in 0..k {
			t += a[i+1]
		}
	}'
silent '	for i in 0..len(a) {
		t += len(filter(a, x => a[i+1] > x))*0
	}'
# a round or the loop ends before
silent '	for i in 0..len(a) {
		if i == len(a)-1 {
			break
		}
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		if i > 2 {
			continue
		}
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		if a[i] == 0 {
			return t
		}
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		assert i+1 < len(a)
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		must(i+1 < len(a))
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		may_exit(a[i])
		t += a[i+1]
	}'
# the length changes
silent '	for i in 0..len(a) {
		push(a, 2)
		t += a[i+1]
	}'
silent '	let b = a
	for i in 0..len(a) {
		push(b, 2)
		t += a[i+1]
	}'
silent '	for i in 0..len(a) {
		grow(box.xs)
		t += a[i+1]
	}'
silent '	var b = a
	for i in 0..len(b) {
		b = [1, 2, 3, 4]
		t += b[i+1]
	}'
silent '	let e: [int] = []
	for i in 0..len(e) {
		t += e[i+1]
	}'

# the program runs and stops as before; a test file has no warning; fix removes `+1` only where that is certain
printf 'fn main() {\n\tlet a = [1, 2]\n\tfor i in 0..len(a)+1 {\n\t\tprint(a[i])\n\t}\n}\n' > r.fdg
"$fledge" run r.fdg > out 2> err
[ "$(cat out)" = "$(printf '1\n2')" ] && grep -q FDG2006 err && grep -q FDG1001 err || fail "run: $(cat out err)"
"$fledge" fix r.fdg > log; "$fledge" run r.fdg > out 2> err
[ "$(cat out)" = "$(printf '1\n2')" ] && [ ! -s err ] && grep -q '0\.\.len(a) {' r.fdg || fail "fix: $(cat log r.fdg err)"
printf 'fn f(a: [int]) -> int {\n\tvar t = 0\n\tfor i in 1..len(a)+1 {\n\t\tt += a[i]\n\t}\n\treturn t\n}\n' > o.fdg; cp o.fdg o2.fdg
"$fledge" fix o.fdg > log; cmp -s o.fdg o2.fdg || fail "fix changed a loop from 1: $(cat o.fdg)"
printf 'test "t" {\n\tlet a = [1]\n\tfor i in 0..len(a) {\n\t\tprint(a[i+1])\n\t}\n}\n' > t.fdg
case $("$fledge" check t.fdg) in *FDG2006*) fail "check of a test" ;; esac

[ $bad = 0 ] && echo "last round: $n cases passed"
exit $bad
