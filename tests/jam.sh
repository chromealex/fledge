#!/bin/bash
# Rounds of an outer loop side by side in release builds (src/jam.rs): which loops qualify, which must not, and the
# same output, errors included, as the interpreter and as a build without it.
# Usage: tests/jam.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

# The name of each function says what must happen: yes_ jams (the number after it: how many loops), no_ never.
cat > p.fdg <<'FLEDGE'
struct Mat {
	n: int
	v: [f64]
}
struct Pt {
	x: f64
	y: f64
}
fn yes1_matmul(a: [f64], b: [f64], c: [f64], n: int) {
	for i in 0..n {
		for k in 0..n {
			let x = a[i*n+k]
			for j in 0..n {
				c[i*n+j] += x*b[k*n+j]
			}
		}
	}
}
fn yes1_fields(a: Mat, b: Mat, c: Mat) {
	for i in 0..a.n {
		for j in 0..b.n {
			var s = 0.0
			for k in 0..b.n {
				s += a.v[i*a.n+k]*b.v[k*b.n+j]
			}
			c.v[i*c.n+j] = s
		}
	}
}
fn yes1_rows(a: [[f64]], b: [[f64]], c: [[f64]], n: int) {
	for i in 0..n {
		let to = c[i]
		for k in 0..n {
			for j in 0..n {
				to[j] += a[i][k]*b[k][j]
			}
		}
	}
}
fn yes1_vector(a: [f64], x: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[i] += a[i*n+j]*x[j]
		}
	}
}
fn yes1_longs(a: [long], y: [long], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*n+j]*long(i)
		}
	}
}
fn weight(i: int, j: int) -> f64 {
	let d = i+j
	return 1.0/f64(d*(d+1)/2+i+1)
}
fn yes1_function(x: [f64], y: [f64], n: int) {
	for i in 0..n {
		var s = 0.0
		for j in 0..n {
			s += weight(i, j)*x[j]
		}
		y[i] = s
	}
}
fn yes1_values(p: [Pt], y: [f64], n: int) {
	for i in 0..n {
		let a = p[i]
		var s = 0.0
		for j in 0..n {
			s += (a.x-p[j].x)*(a.y-p[j].y)
		}
		y[i] = s
	}
}
fn yes1_after(a: [f64], n: int) -> f64 {
	var all = 1.0
	for i in 0..n {
		var s = 0.0
		for j in 0..n {
			s += a[i*n+j]
		}
		all = all*0.5+s
	}
	return all
}
// the order of the additions would change
fn no_total(a: [f64], n: int) -> f64 {
	var s = 0.0
	for i in 0..n {
		for j in 0..n {
			s += a[i*n+j]
		}
	}
	return s
}
fn no_total_item(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[0] += a[i*n+j]
		}
	}
}
// a round reads what the round before has written further on
fn no_next(a: [f64], n: int) {
	for t in 0..n {
		for j in 0..n-1 {
			a[j] = (a[j]+a[j+1])*0.5
		}
	}
}
fn no_before(a: [f64], n: int) {
	for t in 0..n {
		for j in 1..n {
			a[j] += a[j-1]
		}
	}
}
fn no_fold(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j/2] += a[i*n+j]
		}
	}
}
fn no_indirect(a: [f64], at: [int], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[at[j]] += a[i*n+j]
		}
	}
}
fn no_break(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			if a[i*n+j] > 1000.0 {
				break
			}
			y[j] += a[i*n+j]
		}
	}
}
fn no_return(a: [f64], y: [f64], n: int) -> int {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*n+j]
		}
		if y[0] > 1.0e9 {
			return i
		}
	}
	return n
}
fn no_bound(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in i..n {
			y[j] += a[i*n+j]
		}
	}
}
fn no_push(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..len(y) {
			y[j] += a[j]
		}
		push(y, 1.0)
	}
}
fn no_print(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*n+j]
		}
		if i == n {
			print(i)
		}
	}
}
fn loud(x: f64) -> f64 {
	if x > 1.0e12 {
		print(x)
	}
	return x
}
fn no_call(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += loud(a[i*n+j])
		}
	}
}
fn no_ints(a: [int], y: [int], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*n+j]
		}
	}
}
fn no_divide(a: [int], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += f64(100/a[j])
		}
	}
}
fn no_row_change(c: [[f64]], d: [[f64]], n: int) {
	for i in 0..n {
		for j in 0..n {
			c[0][j] += d[i][j]
		}
		c[0] = d[0]
	}
}
fn no_short(a: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..4 {
			y[j] += a[i*4+j]
		}
	}
}
fn no_gain(a: [f64], b: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			b[i*n+j] = a[i*n+j]*2.0
		}
	}
}
fn items(n: int, by: int) -> [f64] {
	let a: [f64] = []
	for i in 0..n {
		push(a, f64(i*by%23-9)/7.0)
	}
	return a
}
fn square(n: int, by: int) -> [[f64]] {
	let a: [[f64]] = []
	for i in 0..n {
		push(a, items(n, by+i))
	}
	return a
}
fn show(what: str, a: [f64]) {
	var h = 0.0
	for x in a {
		h = h*0.97+x
	}
	print($"{what} {h}")
}
fn main() {
	for n in [1, 4, 8, 11, 21] {
		let s = n*n
		let a = items(s, 5)
		let b = items(s, 7)
		let c = items(s, 3)
		yes1_matmul(a, b, c, n)
		show("matmul", c)
		yes1_matmul(a, c, c, n)
		show("matmul, c twice", c)
		yes1_matmul(c, b, c, n)
		show("matmul, c twice again", c)
		let m = Mat { n: n, v: c }
		yes1_fields(Mat { n: n, v: a }, Mat { n: n, v: b }, m)
		show("fields", c)
		yes1_fields(m, Mat { n: n, v: b }, m)
		show("fields, the same", c)
		let d = square(n, 4)
		let e = square(n, 6)
		yes1_rows(d, e, square(n, 5), n)
		if n > 4 {
			e[1] = e[2]
			d[3] = d[4]
			yes1_rows(e, d, d, n)
			yes1_rows(d, d, e, n)
		}
		for i in 0..n {
			show("rows", d[i])
			show("rows", e[i])
		}
		let y = items(n, 2)
		yes1_vector(a, b, y, n)
		show("vector", y)
		yes1_vector(a, y, y, n)
		show("vector, the same", y)
		let l = array(n, long(3))
		let k = array(s, long(5))
		k[s/2] = 4611686018427387904
		yes1_longs(k, l, n)
		print(sum(l))
		yes1_function(b, y, n)
		show("function", y)
		yes1_function(y, y, n)
		show("function, the same", y)
		let p = array(n, Pt { x: 1.0, y: 2.0 })
		p[n/2] = Pt { x: 0.3, y: -7.5 }
		yes1_values(p, y, n)
		show("values", y)
		print(yes1_after(a, n))
		print(no_total(a, n))
		no_total_item(a, y, n)
		no_next(y, n)
		no_before(y, n)
		no_fold(a, y, n)
		no_indirect(a, array(n, 0), y, n)
		no_break(a, y, n)
		print(no_return(a, y, n))
		no_bound(a, y, n)
		no_print(a, y, n)
		no_call(a, y, n)
		no_divide(array(n, 7), y, n)
		no_gain(a, b, n)
		no_push(items(100, 3), y, n)
		no_short(items(4*n, 3), items(9, 1), n)
		show("rest", y)
		let z = array(n, 1)
		no_ints(array(s, 2), z, n)
		print(sum(z))
		no_row_change(d, e, n)
		show("row", d[0])
	}
}
FLEDGE
"$fledge" build --release --emit-c p.c p.fdg -o p > log || { cat log; echo "FAIL build"; exit 1; }
awk '
	/^(static )?[a-zA-Z0-9_]+ \*?f_[a-z0-9_]+\(.*\{$/ { name = $0; sub(/\(.*/, "", name); sub(/.*f_/, "", name) }
	/\/\* jam [0-9x]+ \*\// { n[name]++ }
	/^(static )?[a-zA-Z0-9_]+ \*?f_(yes|no)[a-z0-9_]+\(.*\{$/ { all[name] = 1 }
	END { for (f in all) { want = f ~ /^no_/ ? 0 : substr(f, 4, 1); if (n[f]+0 != want) print "FAIL " f ": " n[f]+0 " loops jammed, not " want; seen++ }
	      if (seen != 25) print "FAIL " seen+0 " functions seen" }' p.c > marks
[ -s marks ] && { cat marks; bad=1; }
FLEDGE_NO_JAM=1 "$fledge" build --release --emit-c q.c p.fdg -o q > log || fail "build with FLEDGE_NO_JAM=1: $(cat log)"
grep -q '/\* jam' q.c && fail "FLEDGE_NO_JAM=1 does not turn it off"
"$fledge" build -g --emit-c g.c p.fdg -o g > log || fail "build -g: $(cat log)"
grep -q '/\* jam' g.c && fail "a debug build has jammed loops"
"$fledge" run --interpret p.fdg > want || fail "run --interpret"
for b in p q; do ./$b > out 2>&1; cmp -s want out || fail "$b: $(diff want out | head -5)"; done

# dense nests as people write them: the pass takes a few and leaves the others alone, with the same output
cat > k.fdg <<'FLEDGE'
fn items(n: int, by: int) -> [f64] {
	let a: [f64] = []
	for i in 0..n {
		push(a, f64(i*by%23-9)/7.0)
	}
	return a
}
fn show(what: str, a: [f64]) {
	var h = 0.0
	for x in a {
		h = h*0.97+x
	}
	print($"{what} {h}")
}
fn jacobi(a: [f64], b: [f64], w: int, h: int) {
	for y in 1..h-1 {
		for x in 1..w-1 {
			b[y*w+x] = 0.25*(a[y*w+x-1]+a[y*w+x+1]+a[(y-1)*w+x]+a[(y+1)*w+x])
		}
	}
}
fn seidel(a: [f64], w: int, h: int) {
	for y in 1..h-1 {
		for x in 1..w-1 {
			a[y*w+x] = 0.25*(a[y*w+x-1]+a[y*w+x+1]+a[(y-1)*w+x]+a[(y+1)*w+x])
		}
	}
}
fn steps(a: [f64], b: [f64], w: int, h: int) {
	for t in 0..6 {
		for y in 1..h-1 {
			for x in 1..w-1 {
				b[y*w+x] = 0.5*a[y*w+x]+0.125*(a[(y-1)*w+x]+a[(y+1)*w+x])
			}
		}
		for i in 0..w*h {
			a[i] = b[i]
		}
	}
}
fn convolve(a: [f64], k: [f64], out: [f64]) {
	for i in 0..len(out) {
		var s = 0.0
		for j in 0..len(k) {
			s += a[i+j]*k[j]
		}
		out[i] = s
	}
}
fn spread(a: [f64], k: [f64], out: [f64]) {
	for i in 0..len(a) {
		for j in 0..len(k) {
			out[i+j] += a[i]*k[j]
		}
	}
}
fn image(a: [f64], k: [f64], out: [f64], w: int, h: int, m: int) {
	for y in 0..h-m+1 {
		for x in 0..w-m+1 {
			var s = 0.0
			for v in 0..m {
				for u in 0..m {
					s += a[(y+v)*w+x+u]*k[v*m+u]
				}
			}
			out[y*w+x] = s
		}
	}
}
fn warshall(d: [[f64]], n: int) {
	for k in 0..n {
		for i in 0..n {
			for j in 0..n {
				if d[i][k]+d[k][j] < d[i][j] {
					d[i][j] = d[i][k]+d[k][j]
				}
			}
		}
	}
}
fn warshall_min(d: [f64], n: int) {
	for k in 0..n {
		for i in 0..n {
			let x = d[i*n+k]
			for j in 0..n {
				d[i*n+j] = min(d[i*n+j], x+d[k*n+j])
			}
		}
	}
}
fn lu(a: [f64], n: int) {
	for k in 0..n {
		for i in k+1..n {
			a[i*n+k] = a[i*n+k]/a[k*n+k]
			let x = a[i*n+k]
			for j in k+1..n {
				a[i*n+j] -= x*a[k*n+j]
			}
		}
	}
}
fn cholesky(a: [f64], n: int) {
	for j in 0..n {
		for i in j..n {
			var s = a[i*n+j]
			for k in 0..j {
				s -= a[i*n+k]*a[j*n+k]
			}
			if i == j {
				a[i*n+j] = sqrt(abs(s)+1.0)
			} else {
				a[i*n+j] = s/a[j*n+j]
			}
		}
	}
}
fn solve(a: [f64], b: [f64], n: int) {
	for i in 0..n {
		var s = b[i]
		for j in 0..i {
			s -= a[i*n+j]*b[j]
		}
		b[i] = s/(a[i*n+i]+20.0)
	}
}
fn covariance(a: [f64], c: [f64], n: int) {
	for i in 0..n {
		for j in i..n {
			var s = 0.0
			for k in 0..n {
				s += a[k*n+i]*a[k*n+j]
			}
			c[i*n+j] = s
			c[j*n+i] = s
		}
	}
}
fn transposed(a: [f64], x: [f64], y: [f64], n: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*n+j]*x[i]
		}
	}
}
fn main() {
	for n in [3, 5, 12, 19, 34] {
		let a = items(n*n, 5)
		let b = items(n*n, 7)
		jacobi(a, b, n, n)
		show("jacobi", b)
		jacobi(a, a, n, n)
		show("jacobi in place", a)
		seidel(a, n, n)
		show("seidel", a)
		steps(a, b, n, n)
		show("steps", a)
		let o = array(n, 0.0)
		let q = items(3*n, 3)
		convolve(q, items(n, 2), o)
		show("convolve", o)
		convolve(q, o, o)
		show("convolve in place", o)
		spread(items(n, 2), items(n, 4), q)
		show("spread", q)
		image(a, items(9, 4), b, n, n, 3)
		show("image", b)
		let d: [[f64]] = []
		for i in 0..n {
			push(d, items(n, i+3))
		}
		warshall(d, n)
		show("warshall", d[n-1])
		let e = items(n*n, 11)
		warshall_min(e, n)
		show("warshall min", e)
		for i in 0..n {
			e[i*n+i] = 40.0+f64(i)
		}
		lu(e, n)
		show("lu", e)
		cholesky(a, n)
		show("cholesky", a)
		solve(a, o, n)
		show("solve", o)
		covariance(b, e, n)
		show("covariance", e)
		covariance(b, b, n)
		show("covariance in place", b)
		transposed(b, o, q, n)
		show("transposed", q)
		transposed(b, o, o, n)
		show("transposed in place", o)
	}
}
FLEDGE
"$fledge" build --release --emit-c k.c k.fdg -o k > log || fail "build: $(cat log)"
"$fledge" run --interpret k.fdg > want 2>&1 || fail "run --interpret k.fdg"
./k > out 2>&1; cmp -s want out || fail "dense nests: $(diff want out | head -5)"
[ "$(wc -l < want)" -eq 85 ] || fail "dense nests: not all of the output"
awk '
	/^(static )?[a-zA-Z0-9_]+ \*?f_[a-z0-9_]+\(.*\{$/ { name = $0; sub(/\(.*/, "", name); sub(/.*f_/, "", name) }
	/\/\* jam [0-9x]+ \*\// { print name }' k.c | sort | tr '\n' ' ' > marks
[ "$(cat marks)" = "convolve covariance transposed " ] || fail "dense nests jammed: $(cat marks)"

# errors: the same one, at the same place, after the same output, wherever it is in the rounds
for at in 0 5 37 40 60 63; do
	cat > e.fdg <<FLEDGE
fn add(a: [f64], b: [[f64]], y: [f64], n: int, by: int) {
	for i in 0..n {
		for j in 0..n {
			y[j] += a[i*by+j]
		}
	}
	print("add")
	for i in 0..n {
		for j in 0..n {
			y[j] += b[i][j]
		}
	}
	print("rows")
}
fn main() {
	let y = array(8, 0.0)
	let b = array(8, array(8, 1.0))
	add(array(64, 1.0), b, y, 8, 8)
	b[$at/8] = array($at%8, 2.0)
	if args()[0] == "short" {
		add(array($at, 1.0), b, y, 8, 8)
	} else if args()[0] == "rows" {
		add(array(64, 1.0), b, y, 8, 8)
	} else {
		add(array(64, 1.0), b, y, 8, 2147483647/7+$at)
	}
}
FLEDGE
	"$fledge" build --release --emit-c e.c e.fdg -o e > log || fail "build: $(cat log)"
	[ "$(grep -c '/\* jam' e.c)" = 2 ] || fail "errors: the loops are not jammed"
	for how in short rows large; do
		"$fledge" run --interpret e.fdg $how > want 2>&1; code=$?
		./e $how > out 2>&1; [ $? = $code ] && cmp -s want out || fail "error at $at, $how: $(cat want out)"
		[ $code = 101 ] || fail "no error at $at, $how"
	done
done
[ $bad = 0 ] && echo "jam tests passed"
exit $bad
