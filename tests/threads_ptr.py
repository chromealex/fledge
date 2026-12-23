#!/usr/bin/env python3
"""A value that holds a `ptr` stays on its thread (spec/concurrency.md). This is the table of the rule: HOLD has every kind
of value that can hold one, WAYS, GLOBAL and ONLY every way to another thread; each pair is FDG0012. The same programs
with a database of sqlite, with plain data, or with a ptr made in the task itself compile. A new kind of type or a new
way between threads gets a line here. Usage: python3 tests/threads_ptr.py FLEDGE"""
import glob, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HEAD = """use http
use jobs
use sqlite
use websocket

link "c"

extern fn malloc(n: long) -> ptr

struct Own {
	p: ptr
	n: int
}

struct Deep {
	o: Own
	n: int
}

struct Box[A] {
	v: A
}

enum Maybe {
	No
	One(ptr)
}

enum Nested {
	Leaf(int)
	Node([Own])
}

struct Plain {
	n: int
	l: [int]
}

interface Go {
	fn go(x: Self) -> int
}

impl Go for Own {
	fn go(x: Own) -> int { return x.n }
}

struct Nop {}

impl Go for Nop {
	fn go(x: Nop) -> int { return 1 }
}

struct HasGo {
	g: Go
}

struct Gen[T] {
	v: T
}

struct List {
	next: List?
	p: ptr
}

struct Opaque {
	f: int
	g: Deep
}

enum Bad {
	A
	P(ptr)
}

fn bad(x: int) -> int!Bad {
	if x > 0 { fail(P(malloc(8))) }
	return 1
}

fn some_go() -> Go? { return own() }

fn own() -> Own { return Own { p: malloc(8), n: 1 } }

fn maybe() -> Own? { return own() }

struct Later {
	o: Own?
	n: int
}

struct Tried {
	o: Own!
	n: int
}

fn some_ptr() -> ptr? { return malloc(8) }

fn tried() -> Own! { return own() }

fn db() -> sqlite.Db {
	if let d = sqlite.open(":memory:") { return d }
	exit(1)
}

"""
# type: an expression that makes one
HOLD = {"Go": "Own { p: malloc(8), n: 1 }", "[Go]": "[own(), Nop {}]", "HasGo": "HasGo { g: own() }", "Go?": "some_go()", "int!Bad": "bad(1)", "[int!Bad]": "[bad(1)]", "Gen[ptr?]": "Gen { v: some_ptr() }", "{str: [Own!]}": "{\"a\": [tried()]}","Opaque": "Opaque { f: 1, g: Deep { o: own(), n: 1 } }", "List": "List { next: none, p: malloc(8) }",
"ptr": "malloc(8)", "Own": "own()", "Deep": "Deep { o: own(), n: 1 }", "[ptr]": "[malloc(8)]", "[Own]": "[own()]", "[[Own]]": "[[own()]]",
        "{int: Own}": "{1: own()}", "Maybe": "Maybe.One(malloc(8))", "Nested": "Nested.Node([own()])", "Box[Own]": "Box { v: own() }", "Own?": "maybe()",
        "Own!": "tried()", "[Own?]": "[maybe()]", "{int: Own?}": "{1: maybe()}", "Later": "Later { o: maybe(), n: 1 }", "Tried": "Tried { o: tried(), n: 1 }", "Box[Own?]": "Box { v: maybe() }",
        "[Later]": "[Later { o: maybe(), n: 1 }]", "ptr?": "some_ptr()"}
FREE = {"int": "3", "Plain": "Plain { n: 1, l: [2] }", "[Plain]": "[Plain { n: 1, l: [2] }]", "sqlite.Db": "db()", "[sqlite.Db]": "[db()]", "Box[sqlite.Db]": "Box { v: db() }"}
# the way to another thread: lines of main, then functions and globals. TT is the type, VV the value.
WAYS = {
    "parallel for": ("let h: TT = VV\n\tlet out = array(4, 0)\n\tparallel for i in 0..4 { out[i] = see(h) }", ""),
    "parallel for, another name": ("let h: TT = VV\n\tlet out = array(4, 0)\n\tparallel for i in 0..4 {\n\t\tlet g = h\n\t\tout[i] = see(g)\n\t}", ""),
    "parallel for, items": ("let hs: [TT] = [VV, VV]\n\tlet out = array(2, 0)\n\tparallel for i in 0..2 { out[i] = see(hs[i]) }", ""),
    "parallel lines": ("let h: TT = VV\n\tparallel {\n\t\tlet a = see(h)\n\t\tlet b = 1\n\t}\n\tprint(a+b)", ""),
    "spawn": ("let h: TT = VV\n\tprint(wait(spawn see(h)))", ""),
    "function value": ("let h: TT = VV\n\tlet f: fn() -> int = () => see(h)\n\tprint(wait(spawn f()))", ""),
    "function value, two names": ("let h: TT = VV\n\tlet f: fn() -> int = () => see(h)\n\tlet g = f\n\tprint(wait(spawn g()))", ""),
    "function value, given": ("let h: TT = VV\n\tprint(later(() => see(h)))", "fn later(f: fn() -> int) -> int { return wait(spawn f()) }\n\n"),
    "function value in another": ("let h: TT = VV\n\tlet f: fn() -> int = () => see(h)\n\tlet g: fn() -> int = () => f()+1\n\tprint(wait(spawn g()))", ""),
    "function value, returned": ("let f = made(VV)\n\tprint(wait(spawn f()))", "fn made(h: TT) -> fn() -> int { return () => see(h) }\n\n"),
    "channel": ("let h: TT = VV\n\tlet c: chan[TT] = channel(1)\n\tsend(c, h)", ""),
    "mutex": ("let h: TT = VV\n\tlet m = mutex(h)\n\tlock m as x { print(see(x)) }", ""),
    "cancellation": ("let t = spawn give()\n\tprint(cancel(t))\n\tprint(see(wait(t)))", "fn give() -> TT {\n\tprint(cancelled())\n\treturn VV\n}\n\n"),
    "result of a task": ("let t = spawn give()\n\tprint(see(wait(t)))", "fn give() -> TT { return VV }\n\n"),
    "result of a line": ("parallel {\n\t\tlet a = give()\n\t\tlet b = 1\n\t}\n\tprint(see(a)+b)", "fn give() -> TT { return VV }\n\n"),
    "function value from a line": ("parallel {\n\t\tlet f = made()\n\t\tlet b = 1\n\t}\n\tprint(f()+b)", "fn made() -> fn() -> int {\n\tlet h: TT = VV\n\treturn () => see(h)\n}\n\n"),
    "function value in a struct, from a line": ("parallel {\n\t\tlet c = made()\n\t\tlet b = 1\n\t}\n\tprint(c.f()+b)", "struct Call {\n\tf: fn() -> int\n}\n\nfn made() -> Call {\n\tlet h: TT = VV\n\treturn Call { f: () => see(h) }\n}\n\n"),
    "function value from a slot": ("let fs: [fn() -> int] = array(4, () => 1)\n\tparallel for i in 0..4 {\n\t\tlet h: TT = VV\n\t\tfs[i] = () => see(h)\n\t}\n\tlet f = fs[0]\n\tprint(f())", ""),
    "function value from a function, in a slot": ("let fs: [fn() -> int] = array(4, () => 1)\n\tparallel for i in 0..4 { fs[i] = made() }\n\tlet f = fs[0]\n\tprint(f())", "fn made() -> fn() -> int {\n\tlet h: TT = VV\n\treturn () => see(h)\n}\n\n"),
    "function value in a struct, array, map": ("let h: TT = VV\n\tlet c = [{1: Call { f: () => see(h) }}]\n\tlet out = array(4, 0)\n\tparallel for i in 0..4 { out[i] = c[0][1].f() }", "struct Call {\n\tf: fn() -> int\n}\n\n"),
    "generic function": ("print(sent(VV))", "fn one[T](x: T) -> int { return 1 }\n\nfn sent[T](x: T) -> int { return wait(spawn one(x)) }\n\n"),
    "channel in a generic function": ("print(sent(VV))", "fn sent[T](x: T) -> int {\n\tlet c: chan[T] = channel(1)\n\tsend(c, x)\n\treturn 1\n}\n\n"),
    "slot": ("let initial: TT = VV\n\tlet o: [TT] = map(range(0, 4), i => initial)\n\tparallel for i in 0..4 { o[i] = VV }", ""),
    "http handler": ("let h: TT = VV\n\tif let s = http.start(0, r => http.text(200, str(see(h)))) { http.stop(s) }", ""),
    "websocket handler": ("let h: TT = VV\n\tif let s = websocket.start(0, c => print(see(h))) { websocket.stop(s) }", ""),
    "timer, again and again": ("let h: TT = VV\n\tlet j = jobs.every(0.1, () => print(see(h)))\n\tprint(jobs.cancel(j))", ""),
    "timer": ("let h: TT = VV\n\tlet j = jobs.after(0.1, () => print(see(h)))\n\tprint(jobs.cancel(j))", ""),
}
GLOBAL = {
    "global in a task": ("print(wait(spawn look()))", "var g_h: TT = VV\n\nfn look() -> int { return see(g_h) }\n\n"),
    "global in parallel for": ("let out = array(4, 0)\n\tparallel for i in 0..4 { out[i] = see(g_h) }", "let g_h: TT = VV\n\n"),
}
ONLY = {  # these take no shared data of any kind, or plain data only
    "job": ("let h: TT = VV\n\tlet g = graph()\n\tlet a = job(g, () => print(see(h)))\n\trun(g)", ""),
    "freeze": ("let h: TT = VV\n\tprint(wait(spawn see(freeze(h))))", ""),
    "ring": ("let r: ring[TT] = ring(4)", ""),
}
INSIDE = {  # made by the task itself: fine for every type
    "made in a task": ("print(wait(spawn work()))", "fn work() -> int {\n\tlet h: TT = VV\n\treturn see(h)\n}\n\n"),
    "made in parallel for": ("let out = array(4, 0)\n\tparallel for i in 0..4 {\n\t\tlet h: TT = VV\n\t\tout[i] = see(h)\n\t}", ""),
}


def program(t, v, way):
    main, more = way
    return HEAD + re.sub("TT|VV", lambda m: t if m[0] == "TT" else v, more + "fn see(h: TT) -> int { return 1 }\n\nfn main() {\n\t" + main + "\n}\n")


# Every place where the compiler, the runtime and the standard modules bring a value or code to another thread, with its
# lines above; "" for what brings no value of the program there.
STATEMENTS = {"For": "parallel for", "Block": "parallel lines", "Lock": "mutex"}
BUILTINS = {"channel": "channel", "send": "channel", "receive": "channel", "close": "", "wait": "result of a task", "mutex": "mutex", "freeze": "freeze",
            "cancel": "cancellation", "cancelled": "cancellation",
            "graph": "", "job": "job", "run": "", "ring": "ring", "ring_push": "ring", "ring_pop": "ring", "ring_read": "ring", "ring_write": "ring",
            "atomic": "", "atomic_add": "", "atomic_get": "", "atomic_set": "", "atomic_cas": "", "atomics": ""}  # atomics hold a long
HANDED = {"fdg_http_serve": "http handler", "fdg_http_start": "http handler", "fdg_jobs_add": "timer", "fdg_websocket_serve": "websocket handler", "fdg_websocket_start": "websocket handler"}
# C functions of std that take a function value and call it on the thread that gave it, or that only check (vk, objc: C may
# call from any thread, which spec/modules/c.md leaves to the program)
STAYS = {"fdg_js_callback", "fdg_js_then", "fdg_js_frames", "fdg_js_later", "fdg_objc_block", "fdg_vk_closure"}
# what threads of their own run, per file; tn_helper: loops of release builds that call no C (src/fast.rs)
THREADS = {"src/runtime.c": {"tn_worker": "parallel for", "tn_task_thread": "spawn", "tn_helper": "", "tn_helper_win": "", "tn_thread_start": "", "f": ""},
           "std/http.c": {"h_work": "http handler", "nc_run": "", "f": ""}, "std/websocket.c": {"w_connection": "websocket handler", "w_accepting": "", "nc_run": "", "f": ""},
           "std/jobs.c": {"j_loop": "timer", "j_loop_win": "timer"}, "std/process.c": {"p_writer": "", "p_reader": ""},
           "std/lib/pngsmall.c": {"fdg_small_work": ""},  # compresses rows of pixels, which the caller holds while it waits
           "std/postgres.c": {"pa_look_thread": "",  # looks up names of servers: copies of C texts, no value of the program
                              "pa_cancel": ""}}  # asks the server to stop a query, with a key of libpq


def entries():
    """Ways to another thread in the sources that the tables above do not know."""
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    text = lambda f: open(os.path.join(root, f), encoding="utf-8").read()
    bad = []

    def same(what, found, known):
        if not found:
            bad.append(f"FAIL found no {what}: the sources changed, so this test must look elsewhere")
        bad.extend(f"FAIL {what} `{x}` is new: how can a value reach another thread through it? Add it to tests/threads_ptr.py" for x in sorted(found - set(known)))
        bad.extend(f"FAIL {what} `{x}` is gone: take it out of tests/threads_ptr.py" for x in sorted(set(known) - found))

    ast, conc = text("src/ast.rs"), text("src/conc.rs")
    same("statement of parallel code", set(re.findall(r"^    (\w+) \{", re.search(r"pub enum Conc \{\n(.*?)\n\}", ast, re.S)[1], re.M)), STATEMENTS)
    names = re.search(r"pub const NAMES: .*?= &\[\n(.*?)\n    \];", ast, re.S)[1]
    same("built-in for threads", set(re.findall(r'\("(\w+)",', names)), BUILTINS)
    same("function of HANDS", set(re.findall(r'"(\w+)"', re.search(r"const HANDS: .*?;", conc)[0])), HANDED)
    given, started = set(), {}
    for f in glob.glob(os.path.join(root, "std/**/*.fdg"), recursive=True):
        given |= {m[1] for m in re.finditer(r'^extern fn \w+\(.*\bfn\(.*"(\w+)"', open(f, encoding="utf-8").read(), re.M)}
    same("C function of std that takes a function value", given, STAYS | set(HANDED))
    for f in ["src/runtime.c", *(os.path.relpath(x, root) for x in glob.glob(os.path.join(root, "std/**/*.c"), recursive=True))]:
        for form in (r"\btn_thread\(([a-z]\w+)\s*,", r"\bnc_spawn\([^,;]+,\s*(\w+)\s*,", r"\b(?:pthread_create|CreateThread)\([^,;]+,[^,;]+,\s*(\w+)\s*,"):
            started.setdefault(f.replace(os.sep, "/"), set()).update(re.findall(form, text(f)))
    started = {f: v for f, v in started.items() if v}
    same("C file that starts threads", set(started), THREADS)
    for f in set(started) & set(THREADS):
        same(f"thread of {f}", started[f], THREADS[f])
    lines = {*STATEMENTS.values(), *BUILTINS.values(), *HANDED.values(), *(x for t in THREADS.values() for x in t.values())} - {""}
    bad.extend(f"FAIL no way is called `{x}`" for x in lines - set(WAYS | GLOBAL | ONLY))
    return bad


def main():
    fledge, bad = os.path.abspath(sys.argv[1]), entries()
    cases = [(t, v, n, w, True) for t, v in HOLD.items() for n, w in (WAYS | GLOBAL | ONLY).items()]
    cases += [(t, v, n, w, False) for t, v in FREE.items() for n, w in WAYS.items()]
    cases += [(t, v, n, w, False) for t, v in HOLD.items() for n, w in INSIDE.items()]
    with tempfile.TemporaryDirectory() as d:
        def one(a):
            k, (t, v, n, w, refused) = a
            f = f"{d}/p{k}.fdg"
            with open(f, "w") as out:
                out.write(program(t, v, w))
            r = subprocess.run([fledge, "check", f], capture_output=True, text=True)
            try:
                errors = json.loads(r.stdout).get("errors", [])
            except ValueError:
                errors = [{"code": "no answer", "message": r.stderr[:200]}]
            if not any(e["code"] == "FDG0012" for e in errors) if refused else errors:
                bad.append(f"FAIL {t}, {n}: {'FDG0012 expected' if refused else 'must compile'}, got " + ("; ".join(f"{e['code']} {e['message']} {e.get('source', '')}" for e in errors) or "no error"))
        with ThreadPoolExecutor(6) as ex:
            list(ex.map(one, enumerate(cases)))
    print("\n".join(sorted(bad)) or f"threads_ptr: ok, {len(cases)} programs")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
