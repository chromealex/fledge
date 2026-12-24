#!/usr/bin/env python3
"""Compile times of generated programs of 10k, 100k and 1M lines (bench/scale/gen.py).

    bench/scale/run.py [SIZES...] [--fledge] [--others] [--no-rust] [--runs N] [--lsp]

Run it through the job wrapper: `job --bench python3 bench/scale/run.py 100k --fledge`.
Prints one markdown row per size and command: wall seconds (best of N) and peak memory of the compiler.

Fledge: check, run (JIT, whole program), build (Cranelift), build --release with an empty cache, the same again
after changing one constant in one module (incremental: only that unit is compiled again), check after the
change. With --lsp and a fledge that has `lsp` (FLEDGE=path): the time from opening main.fdg to its diagnostics,
from a change of it to new diagnostics, and of a hover.
Others (--others): the plain program (the same modules, structs and call graph in every language) in C (clang
-O0 and -O2, one process per file, all cores, then link), Rust (cargo build, cargo build --release, and again
after one change) and Go (go build, and again after one change).
"""
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
FLEDGE = os.environ.get("FLEDGE") or os.path.join(ROOT, "target", "release", "fledge")
OUT = os.path.join(HERE, "out")
TMP = os.path.join(OUT, "tmp")
sys.path.insert(0, HERE)
import gen  # noqa: E402

JOBS = os.cpu_count() or 4


def timed(cmd, cwd, env=None):
    """Wall seconds, peak memory in MB, output."""
    e = dict(os.environ)
    e.pop("ANTHROPIC_BASE_URL", None)
    e.pop("OPENAI_BASE_URL", None)
    e.update(env or {})
    t = time.perf_counter()
    if sys.platform == "darwin":
        r = subprocess.run(["/usr/bin/time", "-l"] + cmd, cwd=cwd, env=e, capture_output=True, text=True)
        m = re.search(r"(\d+)\s+maximum resident set size", r.stderr)
        mb = int(m.group(1)) / 1e6 if m else 0
    else:
        r = subprocess.run(["/usr/bin/time", "-f", "%M"] + cmd, cwd=cwd, env=e, capture_output=True, text=True)
        mb = int(r.stderr.strip().splitlines()[-1]) / 1e3
    dt = time.perf_counter() - t
    if r.returncode != 0:
        sys.exit(f"{' '.join(cmd)} failed in {cwd}:\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
    return dt, mb, r.stdout


def best(n, f):
    rs = [f() for _ in range(n)]
    return min(r[0] for r in rs), max(r[1] for r in rs), rs[-1][2]


def source(lang, size, plain=False):
    tag = lang + ("-plain" if plain and lang == "fdg" else "")
    d = os.path.join(OUT, f"{tag}-{size}")
    if not os.path.isdir(d):
        gen.generate(gen.parse_size(size), d, lang, plain)
    return d


def count_lines(d, ext):
    n = 0
    for root, _, files in os.walk(d):
        if "target" in root:
            continue
        for f in files:
            if f.endswith(ext):
                with open(os.path.join(root, f)) as fh:
                    n += sum(1 for _ in fh)
    return n


def one_change(d, ext):
    """A file in the middle of the program, and the same file with one constant changed."""
    files = sorted(os.path.join(r, f) for r, _, fs in os.walk(d) if "target" not in r for f in fs if f.endswith(ext) and f not in ("main" + ext, "index" + ext, "mod.rs", "common.h"))
    f = files[len(files) // 2]
    text = open(f).read()
    if ext == ".fdg":
        new = re.sub(r"const SCALE = (\d+)", lambda m: f"const SCALE = {int(m.group(1)) + 1}", text, count=1)
    elif ext == ".c":
        new = re.sub(r"#define SCALE (\d+)", lambda m: f"#define SCALE {int(m.group(1)) + 1}", text, count=1)
    else:
        new = re.sub(r"(% ?1000003) \+ 1", r"\1 + 2", text, count=1)  # gofmt writes seed%1000003
    assert new != text, f
    return f, text, new


def row(cells):
    print("| " + " | ".join(str(c) for c in cells) + " |", flush=True)


def fmt(t, mb=None):
    s = f"{t:.3g}" if t < 100 else f"{t:.0f}"
    return s if mb is None else f"{s} ({mb:.0f} MB)"


def fledge(size, runs, lsp):
    d = source("fdg", size)
    lines = count_lines(d, ".fdg")
    os.makedirs(TMP, exist_ok=True)
    exe = os.path.join(TMP, "prog")
    check = best(runs, lambda: timed([FLEDGE, "check", "main.fdg"], d))
    run = best(runs, lambda: timed([FLEDGE, "run", "main.fdg"], d))
    want = run[2]
    fast = best(runs, lambda: timed([FLEDGE, "build", "main.fdg", "-o", exe], d))
    assert timed([exe], d)[2] == want, "build: output differs from run"
    cache = os.path.join(TMP, "cache")

    def cold():
        shutil.rmtree(cache, ignore_errors=True)
        return timed([FLEDGE, "build", "--release", "main.fdg", "-o", exe], d, {"FLEDGE_CACHE": cache})
    rel = best(1, cold)
    assert timed([exe], d)[2] == want, "build --release: output differs from run"
    warm = best(runs, lambda: timed([FLEDGE, "build", "--release", "main.fdg", "-o", exe], d, {"FLEDGE_CACHE": cache}))
    f, old, new = one_change(d, ".fdg")
    try:
        open(f, "w").write(new)
        incr = best(1, lambda: timed([FLEDGE, "build", "--release", "main.fdg", "-o", exe], d, {"FLEDGE_CACHE": cache}))
        changed = timed([FLEDGE, "run", "main.fdg"], d)[2]
        assert timed([exe], d)[2] == changed, "incremental build: output differs from run"
        recheck = best(runs, lambda: timed([FLEDGE, "check", "main.fdg"], d))
    finally:
        open(f, "w").write(old)
    shutil.rmtree(cache, ignore_errors=True)
    cells = [f"{size} ({lines} lines)", fmt(*check[:2]), fmt(*run[:2]), fmt(*fast[:2]), fmt(*rel[:2]), fmt(warm[0]), fmt(*incr[:2]), fmt(recheck[0])]
    if lsp:
        cells += lsp_times(d)
    row(cells)


def lsp_times(d):
    """Seconds from didOpen of main.fdg to its diagnostics, and from a change of main.fdg to new diagnostics."""
    import json
    p = subprocess.Popen([FLEDGE, "lsp"], cwd=d, stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def send(msg):
        b = json.dumps(msg).encode()
        p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b)
        p.stdin.flush()

    def recv_until(pred):
        while True:
            n = 0
            while True:
                line = p.stdout.readline()
                if line in (b"\r\n", b""):
                    break
                if line.lower().startswith(b"content-length:"):
                    n = int(line.split(b":")[1])
            m = json.loads(p.stdout.read(n))
            if pred(m):
                return m
    diags = lambda m: m.get("method") == "textDocument/publishDiagnostics"
    main = os.path.join(d, "main.fdg")
    uri = "file://" + main
    text = open(main).read()
    send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"rootUri": "file://" + d, "capabilities": {}}})
    recv_until(lambda m: m.get("id") == 1)
    send({"jsonrpc": "2.0", "method": "initialized", "params": {}})
    t = time.perf_counter()
    send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "fledge", "version": 1, "text": text}}})
    recv_until(diags)
    opened = time.perf_counter() - t
    t = time.perf_counter()
    send({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": text + "// an edit\n"}]}})
    recv_until(diags)
    changed = time.perf_counter() - t
    t = time.perf_counter()
    send({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {"textDocument": {"uri": uri}, "position": {"line": len(text.splitlines()) - 3, "character": 12}}})
    recv_until(lambda m: m.get("id") == 2)
    hover = time.perf_counter() - t
    send({"jsonrpc": "2.0", "id": 3, "method": "shutdown"})
    send({"jsonrpc": "2.0", "method": "exit"})
    p.wait(timeout=60)
    return [fmt(opened), fmt(changed), fmt(hover)]


def others(size, runs, rust=True):
    want = None
    # C: one clang per file on all cores, then one link
    d = source("c", size)
    lines = count_lines(d, ".c") + count_lines(d, ".h")
    exe = os.path.join(TMP, "cprog")
    os.makedirs(TMP, exist_ok=True)
    for opt in ("-O0", "-O2"):
        objs = os.path.join(TMP, "cobj")

        def build():
            shutil.rmtree(objs, ignore_errors=True)
            os.makedirs(objs)
            cmd = f"ls *.c | xargs -P {JOBS} -I{{}} clang {opt} -w -c {{}} -o {objs}/{{}}.o && clang {objs}/*.o -o {exe}"
            return timed(["sh", "-c", cmd], d)
        t = best(runs, build)
        out = timed([exe], d)[2]
        want = want or out
        assert out == want, "C output differs"
        row([f"{size} C ({lines} lines)", f"clang {opt}", fmt(t[0]), ""])
    # Rust: one crate, as one Fledge program is one unit of compilation
    d = source("rs", size)
    lines = count_lines(os.path.join(d, "src"), ".rs")
    tgt = os.path.join(TMP, "rtarget")
    for prof in ("debug", "release") if rust else ():
        shutil.rmtree(tgt, ignore_errors=True)
        args = ["cargo", "build", "-q"] + (["--release"] if prof == "release" else [])
        env = {"CARGO_TARGET_DIR": tgt, "CARGO_INCREMENTAL": "1"}
        t = best(1, lambda: timed(args, d, env))
        assert timed([os.path.join(tgt, prof, "scale")], d)[2] == want, "Rust output differs"
        f, old, new = one_change(d, ".rs")
        try:
            open(f, "w").write(new)
            i = best(1, lambda: timed(args, d, env))
        finally:
            open(f, "w").write(old)
        row([f"{size} Rust ({lines} lines)", f"cargo build {prof}", fmt(t[0], t[1]), fmt(i[0])])
    shutil.rmtree(tgt, ignore_errors=True)
    # Go
    d = source("go", size)
    lines = count_lines(d, ".go")
    gocache = os.path.join(TMP, "gocache")
    shutil.rmtree(gocache, ignore_errors=True)
    env = {"GOCACHE": gocache, "GOFLAGS": "-mod=mod"}
    t = best(1, lambda: timed(["go", "build", "-o", exe, "."], d, env))
    assert timed([exe], d)[2] == want, "Go output differs"
    f, old, new = one_change(d, ".go")
    try:
        open(f, "w").write(new)
        i = best(1, lambda: timed(["go", "build", "-o", exe, "."], d, env))
    finally:
        open(f, "w").write(old)
    shutil.rmtree(gocache, ignore_errors=True)
    row([f"{size} Go ({lines} lines)", "go build", fmt(t[0], t[1]), fmt(i[0])])
    # Fledge on the same plain program
    d = source("fdg", size, plain=True)
    lines = count_lines(d, ".fdg")
    assert timed([FLEDGE, "run", "main.fdg"], d)[2] == want, "plain Fledge output differs"
    c = best(runs, lambda: timed([FLEDGE, "check", "main.fdg"], d))
    row([f"{size} Fledge plain ({lines} lines)", "check", fmt(*c[:2]), ""])
    b = best(runs, lambda: timed([FLEDGE, "build", "main.fdg", "-o", exe], d))
    row([f"{size} Fledge plain ({lines} lines)", "build", fmt(*b[:2]), ""])
    cache = os.path.join(TMP, "cache")
    shutil.rmtree(cache, ignore_errors=True)
    r = best(1, lambda: timed([FLEDGE, "build", "--release", "main.fdg", "-o", exe], d, {"FLEDGE_CACHE": cache}))
    f, old, new = one_change(d, ".fdg")
    try:
        open(f, "w").write(new)
        i = best(1, lambda: timed([FLEDGE, "build", "--release", "main.fdg", "-o", exe], d, {"FLEDGE_CACHE": cache}))
    finally:
        open(f, "w").write(old)
    shutil.rmtree(cache, ignore_errors=True)
    row([f"{size} Fledge plain ({lines} lines)", "build --release", fmt(*r[:2]), fmt(i[0])])


if __name__ == "__main__":
    args = sys.argv[1:]
    runs = 3
    if "--runs" in args:
        i = args.index("--runs")
        runs = int(args[i + 1])
        del args[i:i + 2]
    flags = {a for a in args if a.startswith("--")}
    sizes = [a for a in args if not a.startswith("--")] or ["10k", "100k", "1m"]
    if "--others" not in flags or "--fledge" in flags:
        head = ["program", "check", "run (JIT)", "build", "build --release (cold)", "release, nothing changed", "release, one change", "check after the change"]
        if "--lsp" in flags:
            head += ["lsp: open", "lsp: change", "lsp: hover"]
        print("<!-- chart: scale-fledge -->")  # for bench/reproduce.py merge
        row(head)
        row(["---"] + ["---:"] * (len(head) - 1))
        for s in sizes:
            fledge(s, runs, "--lsp" in flags)
    if "--others" in flags:
        row(["program", "compiler", "full build, s (peak memory)", "after one change, s"])
        row(["---", "---", "---:", "---:"])
        for s in sizes:
            others(s, runs, "--no-rust" not in flags)
