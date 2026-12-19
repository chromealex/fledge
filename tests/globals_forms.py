"""Which globals parallel code may read: a `let` that nothing changes, under no name. Each program changes (or only
reads) a global in one way and then reads it in a parallel loop. A change of what the loop reads must be FDG0012; the
others give the same output with 1 and 28 threads, in `run` and `run --interpret`.
Also: 1,500 tables and 1,500 loops are checked in about the time of the same program without `parallel`.

  python3 tests/globals_forms.py <fledge>"""
import os, subprocess, sys, tempfile, time

F = os.path.abspath(sys.argv[1])
os.chdir(tempfile.mkdtemp())
HEAD = """value struct P {
	a: int
	b: int
}
struct H { x: [int] }

fn mk() -> [int] { return map(range(0, 100), i => i) }

let T: [int] = mk()
let PS: [P] = map(range(0, 100), i => P { a: i, b: 0 })
let M: {int: P} = {1: P { a: 1, b: 2 }}
let M2: {int: int} = {1: 5}
let ONE: P = P { a: 1, b: 2 }
let SS: [str] = map(range(0, 100), i => "s"+str(i))

fn store(a: [int]) { a[0] = -1 }
fn id[X](x: X) -> X { return x }
"""
READ = """	let out = array(100, 0)
	parallel for i in 0..100 { out[i] = T[i]+PS[i].a+ONE.a+M2[1]+len(SS[i]) }
	print(sum(out))
"""
REFUSED = {
    "another name": "let b = T\n\tb[0] = 9",
    "a function changes it": "store(T)",
    "a function returns it": "let r = give()\n\tr[0] = 9",
    "a function value holds it": "let f: fn() = () => push(T, 1)\n\tf()",
    "a struct holds it": "let h = H { x: T }\n\th.x[0] = 9",
    "a generic function returns it": "let r = id(T)\n\tr[0] = 1",
    "the same, only read": "let r = id(T)\n\tprint(len(r))",
    "a field of an item": "PS[0].a = 1000",
    "an entry of a map": "M2[2] = 5",
    "a field of a value struct": "ONE.a = 7",
    "under a condition": "if len(args())>5 { T[0] = 1 }",
    "one of two arrays": "let b = match len(args())>5 {\n\t\ttrue => T\n\t\tfalse => [1]\n\t}\n\tb[0] = 7",
    "an array holds it": "let b = [T]\n\tb[0][0] = 5",
    "sort": "sort(T)",
    "reverse": "reverse(T)",
    "+=": "T[0] += 1",
    "sort_by": "sort_by(T, x => -x)",
    "an optional holds it": "let b: [int]? = T\n\tif let c = b { c[0] = 4 }",
}
FINE = {
    "only read": "",
    "a slice": "let s = T[0..50]\n\ts[0] = 1000",
    "a slice of all": "let s = T[0..len(T)]\n\ts[0] = 1000\n\tprint(T[0])",
    "copy": "let s = copy(T)\n\ts[0] = 1000",
    "map": "let s = map(T, x => x)\n\ts[0] = 1000",
    "filter": "let s = filter(T, x => x>=0)\n\ts[0] = 1000",
    "unique": "let s = unique(T)\n\ts[0] = 1000",
    "a copy of each item": "for p in PS {\n\t\tvar q = p\n\t\tq.a = 1000\n\t\tif q.a==0 { print(1) }\n\t}",
    "a copy of an item": "var q = PS[0]\n\tq.a = 1000\n\tprint(q.a)",
    "a copy of an entry": "var q = M[1]\n\tq.a = 1000\n\tprint(q.a)",
    "another global changes": "M[1].a = 1000",
    "a copy of a value struct": "var q = ONE\n\tq.a = 1000\n\tprint(q.a)",
    "get": "print(get(M2, 1, 0))",
    "keys": "let k = keys(M2)\n\tpush(k, 3)",
    "min": "print(min(T))",
    "for": "for x in T { if x>1000 { print(x) } }",
    "map of value structs": "let k = map(PS, p => p)\n\tk[0].a = 1000",
}
bad = 0


def fail(what, text):
    global bad
    bad = 1
    print("FAIL", what + ":", text[:400])


def fledge(*a, threads="28"):
    r = subprocess.run([F, *a], capture_output=True, encoding="utf-8", env=os.environ | {"FLEDGE_THREADS": threads})
    return r.stdout + r.stderr


for forms, refused in (REFUSED, True), (FINE, False):
    for name, body in forms.items():
        give = "fn give() -> [int] { return T }\n" if "give()" in body else ""
        with open("a.fdg", "w") as f:
            f.write(HEAD + give + "\nfn main() {\n" + (f"\t{body}\n" if body else "") + READ + "}\n")
        out = fledge("check", "a.fdg")
        if refused:
            if '"code":"FDG0012"' not in out:
                fail(name, out)
            continue
        if '"ok":true' not in out:
            fail(name, out)
            continue
        got = {fledge("run", *m, "a.fdg", threads=t) for m in ([], ["--interpret"]) for t in ("1", "28")}
        if len(got) != 1 or not next(iter(got)).endswith("10790\n"):
            fail(name, str(got))

n = 1500
for name, loop in ("plain.fdg", "for"), ("parallel.fdg", "parallel for"):
    with open(name, "w") as f:
        f.writelines(f"let T{i} = [{i}, 2]\n" for i in range(n))
        f.writelines(f"fn f{i}() -> long {{\n\tlet out = array(4, 0)\n\t{loop} i in 0..4 {{ out[i] = T{i}[i%2]+T{(i+1)%n}[0] }}\n\treturn sum(out)\n}}\n" for i in range(n))
        f.write("fn main() { print(f0()) }\n")


def seconds(name):
    best = 1e9
    for _ in range(3):
        t = time.time()
        out = fledge("check", name)
        best = min(best, time.time() - t)
        if '"ok":true' not in out:
            fail(name, out)
    return best


a, b = seconds("plain.fdg"), seconds("parallel.fdg")
if b > 5 * a + 1:
    fail("1,500 tables", f"check takes {b:.2f} s, without `parallel` {a:.2f} s")
sys.exit(bad)
