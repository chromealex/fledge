#!/usr/bin/env python3
"""The Computer Language Benchmarks Game, ten tasks: Fledge ports next to the published programs.

Usage (from anywhere):
  bench.py select              pick, per task and language, the fastest published program that builds and gives
                               the official output here (macOS arm64), unchanged; writes programs.json and copies
                               the sources to programs/. Needs upstream/ (see README.md).
  bench.py verify [--small]    build everything, check every program against the official output (small n) and
                               every Fledge port against the C program at the measured n.
  bench.py measure [RUNS]      best of RUNS (5) per program at the official n; writes results.json
  bench.py tables              README tables and charts from results.json

Build output goes to target/public-clbg/ of the repository. Only standard compilers and interpreters are used.
"""
import csv, html, json, os, platform, re, shutil, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import builds  # noqa: E402
import native  # noqa: E402
UP = os.path.join(HERE, "upstream")
PUB = os.path.join(UP, "repo", "public")
SRC = os.path.join(UP, "src")
OUT = os.path.join(ROOT, "target", "public-clbg")
PROGS = os.path.join(HERE, "programs")
BREW = "/opt/homebrew/opt"

# check: n of the official output file; full: the n of the published measurements; interp: n for the interpreter
# table (a smaller official size, so that every interpreter finishes in seconds); input: the fasta n whose output is
# the standard input (0 = none)
TASKS = {
    "nbody": dict(check=1000, full=50000000, interp=500000),
    "fannkuchredux": dict(check=7, full=12, interp=10),
    "spectralnorm": dict(check=100, full=5500, interp=1000),
    "binarytrees": dict(check=10, full=21, interp=16),
    "mandelbrot": dict(check=200, full=16000, interp=1000),
    "fasta": dict(check=1000, full=25000000, interp=2500000),
    "knucleotide": dict(check=0, full=0, interp=0, input=25000000, interp_input=2500000),
    "revcomp": dict(check=0, full=0, interp=0, input=100000000, interp_input=2500000),
    "pidigits": dict(check=30, full=10000, interp=2000),
    "regexredux": dict(check=0, full=0, interp=0, input=5000000, interp_input=500000),
}
COMPILED = ["gcc", "gpp", "rust"]                 # C, C++, Rust: the compiled table
MANAGED = ["go", "javavm", "csharpcore", "swift"]   # also in the compiled table (owner: compare with C#, Java, ...)
SCRIPT = ["node", "python3", "php", "ruby", "lua"]  # interpreters
EXT = {"csharpcore": "csharp", "swift": "swift", "gcc": "gcc", "gpp": "gpp", "rust": "rust", "go": "go", "java": "java", "javavm": "java", "node": "node", "python3": "python3",
       "php": "php", "ruby": "ruby", "lua": "lua"}
NAME = {"csharpcore": "C#", "swift": "Swift", "gcc": "C", "gpp": "C++", "rust": "Rust", "go": "Go", "java": "Java", "javavm": "Java", "node": "Node.js", "python3": "Python",
        "php": "PHP", "ruby": "Ruby", "lua": "Lua"}


def sh(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, **kw)


# ---------------------------------------------------------------- published programs

# programs that pass the check size but give wrong output at the measured sizes here (found by `verify`)
EXCLUDE = {("fasta", "node", "5"): "output at n=2500000 differs from C and from run to run (its worker threads)"}


def candidates(task, lang):
    """(id, seconds) of the published programs, fastest first, at the largest n"""
    rows = [r for r in csv.DictReader(open(os.path.join(PUB, "data", "data.csv")))
            if r["name"] == task and r["lang"] == lang and int(r["status"]) == 0]
    if not rows:
        return []
    n = max(int(r["n"]) for r in rows)
    rows = sorted([r for r in rows if int(r["n"]) == n], key=lambda r: float(r["elapsed-time(s)"]))
    return [(r["id"], float(r["elapsed-time(s)"])) for r in rows]


def page(task, lang, pid):
    p = os.path.join(PUB, "program", f"{task}-{lang}-{pid}.html")
    if not os.path.exists(p):
        return "", ""
    t = re.sub(r"<[^>]+>", "", html.unescape(open(p, encoding="utf-8", errors="replace").read()))
    i, j = t.find("MAKE:"), t.find("COMMAND LINE:")
    make = t[i + 5:t.find("to complete", i)].strip() if i >= 0 else ""
    run = t[j + 13:t.find("PROGRAM OUTPUT", j)].strip().splitlines()[0] if j >= 0 else ""
    return make, run


def source_name(task, lang, pid):
    e = EXT[lang]
    return f"{task}.{e}" if pid == "1" else f"{task}.{e}-{pid}.{e}"


# compiler flags of the published make lines that mean the same on macOS arm64, and the libraries' folders here
def c_flags(make):
    words = make.replace("\\", " ").split()
    keep, libs = [], []
    for w in words:
        if w.startswith("-std=") or w.startswith("-D") or w in ("-pthread", "-fno-rtti", "-fno-exceptions", "-funroll-loops",
                                                              "-ffast-math", "-fno-math-errno") or w.startswith("-O0"):
            keep.append(w)
        elif w == "-fopenmp":
            keep += ["-Xclang", "-fopenmp", f"-I{BREW}/libomp/include"]
            libs += [f"-L{BREW}/libomp/lib", "-lomp"]
        elif w == "-IInclude":
            keep.append("-I" + os.path.join(HERE, "include"))
        elif w.startswith("-I/usr/include/apr"):
            keep.append(f"-I{BREW}/apr/libexec/include/apr-1")
        elif w.startswith("-l"):
            lib = {"-lgomp": "-lomp"}.get(w, w)
            if lib in libs:
                continue
            libs.append(lib)
    for pkg, flag in (("apr/libexec", "-lapr-1"), ("gmp", "-lgmp"), ("gmp", "-lgmpxx"), ("pcre2", "-lpcre2-8"), ("boost", "-lboost")):
        if any(l.startswith(flag) for l in libs):
            keep.append(f"-I{BREW}/{pkg}/include")
            libs.insert(0, f"-L{BREW}/{pkg}/lib")
    if any(l == "-lomp" for l in libs) and f"-L{BREW}/libomp/lib" not in libs:
        libs.insert(0, f"-L{BREW}/libomp/lib")
        keep += [f"-I{BREW}/libomp/include"]
    if "#pragma omp" in make:
        pass
    keep.append(f"-I{BREW}/boost/include")
    return keep, libs


RUST = os.path.join(HERE, "rust")


def build(task, lang, pid, src, out, make=None):
    """commands that build src into out with the flags of the published make line; None if there is no build"""
    if make is None:
        make, _ = page(task, lang, pid)
    d = os.path.dirname(out)
    if lang in ("gcc", "gpp"):
        keep, libs = c_flags(make)
        cc = "clang" if lang == "gcc" else "clang++"
        x = ["-x", "c"] if lang == "gcc" else ["-x", "c++"]
        return [[cc, "-O3", "-fomit-frame-pointer", "-mcpu=native", *keep, *x, src, "-x", "none", "-o", out, *libs, "-lm"]]
    if lang == "rust":
        bin_name = f"{task}_{pid}"
        dst = os.path.join(RUST, "src", "bin", bin_name + ".rs")
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copy(src, dst)
        exe = os.path.join(OUT, "cargo", "release", bin_name)
        return [["sh", "-c", f"cd {RUST} && cargo build --release -q --bin {bin_name}"],
                ["cp", exe, out]]
    if lang == "go":
        g = os.path.join(d, "go-" + os.path.basename(out))
        os.makedirs(g, exist_ok=True)
        shutil.copy(src, os.path.join(g, "main.go"))
        return [["sh", "-c", f"cd {g} && (test -f go.mod || go mod init bench >/dev/null 2>&1) && go mod tidy >/dev/null 2>&1; go build -o {out} ."]]
    if lang == "csharpcore":
        d = out + ".cs"
        os.makedirs(d, exist_ok=True)
        shutil.copy(src, os.path.join(d, "Program.cs"))
        shutil.copy(os.path.join(HERE, "csharp", "program.csproj"), d)
        return [["dotnet", "build", d, "-c", "Release", "-r", "osx-arm64", "-o", os.path.join(d, "bin"), "--nologo", "-v", "q"],
                ["ln", "-sf", os.path.join(d, "bin", "program"), out]]
    if lang == "swift":
        sw = out + ".swift"
        shutil.copy(src, sw)
        return [["swiftc", sw, "-Ounchecked", "-wmo", "-o", out]]
    if lang in ("java", "javavm"):
        j = out + ".classes"
        os.makedirs(j, exist_ok=True)
        cls = re.search(r"(?:public\s+)?(?:final\s+)?class\s+(\w+)", open(src, errors="replace").read()).group(1)
        jsrc = os.path.join(j, cls + ".java")
        shutil.copy(src, jsrc)
        return [[f"{BREW}/openjdk/bin/javac", "-d", j, jsrc]]
    return None


def interpreter_cmd(lang, src, out, run_line):
    """the command that runs a program of an interpreted or JVM language, with the published options"""
    if lang in ("java", "javavm"):
        cls = re.search(r"(?:public\s+)?(?:final\s+)?class\s+(\w+)", open(src, errors="replace").read()).group(1)
        opts = [w for w in run_line.split() if w.startswith("-X") or w.startswith("--enable") or w.startswith("--add")]
        return [f"{BREW}/openjdk/bin/java", *opts, "-cp", out + ".classes", cls]
    if lang == "node":
        js = out + ".js"
        shutil.copy(src, js)
        opts = [w for w in run_line.split()[1:] if w.startswith("--")]
        return ["node", *opts, js]
    if lang == "python3":
        py = out + ".py"
        shutil.copy(src, py)
        return ["python3", "-OO", py]
    if lang == "php":
        return ["php", "-n", "-dopcache.enable_cli=1", "-dopcache.jit=tracing", "-dopcache.jit_buffer_size=64M", src]
    if lang == "ruby":
        return ["ruby", "--yjit", "-W0", src]
    if lang == "lua":
        return ["lua", src]
    return [out]


def expected(task):
    """the official output for the check size"""
    f = {"mandelbrot": "mandelbrot-output.pbm"}.get(task, f"{task}-output.txt")
    return open(os.path.join(PUB, "download", f), "rb").read()


def official_input(task):
    """the official 10 KB input, with Unix line ends (the files of the site have Windows ones)"""
    p = os.path.join(PUB, "download", f"{task}-input.txt")
    if not os.path.exists(p):
        return None
    q = os.path.join(OUT, f"{task}-input.txt")
    open(q, "wb").write(open(p, "rb").read().replace(b"\r\n", b"\n"))
    return q


def run(cmd, n, stdin=None, timeout=600):
    args = [str(n)] if n else ["0"]
    with open(stdin, "rb") if stdin else open(os.devnull, "rb") as f:
        try:
            r = subprocess.run(cmd + args, stdin=f, capture_output=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return None, b"timeout"
    return r.stdout if r.returncode == 0 else None, r.stderr


def same(task, got, want):
    if got is None:
        return False
    if task == "mandelbrot":
        return got == want
    want = want.replace(b"\r\n", b"\n")  # the files of the site have Windows line ends
    return got.rstrip(b"\n") == want.rstrip(b"\n")


def select(langs, tasks):
    os.makedirs(OUT, exist_ok=True)
    chosen = json.load(open(os.path.join(HERE, "programs.json"))) if os.path.exists(os.path.join(HERE, "programs.json")) else {}
    for task in tasks:
        cfg = TASKS[task]
        want = expected(task)
        for lang in langs:
            tried = []
            for pid, secs in candidates(task, lang):
                name = source_name(task, lang, pid)
                src = os.path.join(SRC, task, name)
                if (task, lang, pid) in EXCLUDE:
                    tried.append(f"#{pid}: {EXCLUDE[(task, lang, pid)]}")
                    continue
                if not os.path.exists(src):
                    tried.append(f"#{pid}: not in the source archive")
                    continue
                out = os.path.join(OUT, f"{task}.{lang}-{pid}")
                ok, why = True, ""
                cmds = build(task, lang, pid, src, out)
                for c in cmds or []:
                    r = sh(c, timeout=900)
                    if r.returncode:
                        ok, why = False, "build: " + (r.stderr.decode(errors="replace").strip().splitlines() or ["?"])[-1][:150]
                        break
                if ok:
                    got, err = run(interpreter_cmd(lang, src, out, page(task, lang, pid)[1]), cfg["check"], official_input(task), timeout=120)
                    if not same(task, got, want):
                        ok, why = False, "output differs" if got is not None else "run: " + (err.decode(errors="replace").strip().splitlines() or ["?"])[-1][:150]
                if ok:
                    mk, rl = page(task, lang, pid)
                    mk = "\n".join(l for l in mk.splitlines() if re.match(r"\s*(/|cp |mv |cd )", l))
                    chosen.setdefault(task, {})[lang] = {"id": pid, "file": name, "published_s": secs,
                                                          "skipped": tried, "make": mk, "run": rl}
                    os.makedirs(os.path.join(PROGS, task), exist_ok=True)
                    shutil.copy(src, os.path.join(PROGS, task, name))
                    print(f"{task} {lang}: #{pid}" + (f"  (skipped {'; '.join(tried)})" if tried else ""), flush=True)
                    break
                tried.append(f"#{pid}: {why}")
            else:
                chosen.setdefault(task, {})[lang] = {"id": None, "skipped": tried}
                print(f"{task} {lang}: NONE ({'; '.join(tried)})", flush=True)
        text = json.dumps(chosen, indent=1).replace(ROOT + "/", "")  # no local paths in the reasons
        open(os.path.join(HERE, "programs.json"), "w").write(text)


# ---------------------------------------------------------------- building, checking, measuring

# columns of the tables: compiled languages (Fledge, C, C++, Rust and the other compiled languages of the site) and
# interpreters (the same programs run from source)
FLEDGE_COLS = {"Fledge release": "release", "Fledge fast": "fast"}
INTERP_FLEDGE = {"Fledge interp": "interp", "Fledge run": "run"}
COMPILED_COLS = ["Fledge release", "Fledge fast", "C", "C++", "Rust", "Go", "Java", "C#", "Swift"]
INTERP_COLS = ["Fledge interp", "Fledge run", "Node.js", "Python", "PyPy", "PHP", "Ruby", "Lua"]
LANG_OF = {"C": "gcc", "C++": "gpp", "Rust": "rust", "Go": "go", "Java": "javavm", "C#": "csharpcore", "Swift": "swift",
           "Node.js": "node", "Python": "python3", "PyPy": "python3", "PHP": "php", "Ruby": "ruby", "Lua": "lua"}


def programs():
    return json.load(open(os.path.join(HERE, "programs.json")))


def fledge_cmd(task, mode):
    src = os.path.join(HERE, "fdg", task + ".fdg")
    exe = os.path.join(OUT, f"{task}.fledge-{mode}")
    if mode == "run":
        return [FLEDGE, "run", src]
    if mode == "interp":
        return [FLEDGE, "run", "--interpret", src]
    return [exe]


def prepare(tasks):
    """builds every program; returns {task: {column: command}}"""
    os.makedirs(OUT, exist_ok=True)
    progs = programs()
    cmds = {}
    for task in tasks:
        c = cmds[task] = {}
        for col, mode in FLEDGE_COLS.items():
            exe = os.path.join(OUT, f"{task}.fledge-{mode}")
            flags = ["--release", "--native"] if mode == "release" else []
            r = None if builds.sealed(OUT) else sh([FLEDGE, "build", *flags, os.path.join(HERE, "fdg", task + ".fdg"), "-o", exe])
            if r and r.returncode:
                sys.exit(r.stdout.decode() + r.stderr.decode())
            c[col] = [exe]
        for col, mode in INTERP_FLEDGE.items():
            c[col] = fledge_cmd(task, mode)
        for col, lang in LANG_OF.items():
            p = progs.get(task, {}).get(lang)
            if not p or not p.get("id"):
                continue
            src = os.path.join(PROGS, task, p["file"])
            out = os.path.join(OUT, f"{task}.{lang}-{p['id']}")
            for b in [] if builds.sealed(OUT) else build(task, lang, p["id"], src, out, p["make"]) or []:
                r = sh(b, timeout=900)
                if r.returncode:
                    sys.exit(f"{b}: {r.stderr.decode(errors='replace')[-800:]}")
            cmd = interpreter_cmd(lang, src, out, p["run"])
            if col == "PyPy":
                if not shutil.which("pypy3"):
                    continue
                cmd = ["pypy3", *cmd[1:]]
            c[col] = cmd
    return cmds


def input_file(n):
    """fasta output of size n, made by the published C fasta program (the Fledge port gives the same bytes)"""
    if not n:
        return None
    f = os.path.join(OUT, f"fasta-{n}.txt")
    if not os.path.exists(f):
        p = programs()["fasta"]["gcc"]
        with open(f + ".part", "wb") as o:
            subprocess.run([os.path.join(OUT, f"fasta.gcc-{p['id']}"), str(n)], stdout=o, check=True)
        os.rename(f + ".part", f)
    return f


def digest(b):
    import hashlib
    return hashlib.md5(b).hexdigest() if b is not None else None


def verify(tasks, small=False):
    """every column at the check size against the official output; every column at the measured sizes against C"""
    cmds = prepare(tasks)
    ok = True
    sums = {}
    for task in tasks:
        cfg = TASKS[task]
        want = expected(task)
        for col, cmd in cmds[task].items():
            got, err = run(cmd, cfg["check"], official_input(task), timeout=300)
            if not same(task, got, want):
                ok = False
                print(f"FAIL {task} {col} (check size): {err.decode(errors='replace')[-300:]}")
                cmds[task][col] = None
        if small:
            continue
        ref = cmds[task]["C"]
        for size, cols, inp in (("full", COMPILED_COLS, cfg.get("input")), ("interp", INTERP_COLS, cfg.get("interp_input"))):
            n = cfg[size]
            stdin = input_file(inp)
            want_sum = digest(run(ref, n, stdin, timeout=900)[0])
            sums[f"{task} {size}"] = (n, inp, want_sum)
            for col in cols:
                if not cmds[task].get(col) or col == "C":
                    continue
                got, err = run(cmds[task][col], n, stdin, timeout=1800)
                if digest(got) != want_sum:
                    ok = False
                    print(f"FAIL {task} {col} ({size} size {n or inp}): output differs from C {err.decode(errors='replace')[-200:]}")
                else:
                    print(f"ok {task} {col} ({size})", flush=True)
    if not small:
        json.dump(sums, open(os.path.join(HERE, "expected", "sizes.json"), "w"), indent=1)
    print("all outputs agree" if ok else "SOME OUTPUTS DIFFER")
    return ok


LAUNCH = os.path.join(OUT, "launch")


def launcher():
    """a small C program that runs a command and writes its wall time and peak memory (as bench/run.py does)"""
    if os.path.exists(LAUNCH):
        return
    src = os.path.join(ROOT, "bench", "run.py")
    code = open(src).read()
    c = code[code.index('open(LAUNCH + ".c", "w").write("""') + 34:code.index('}""")') + 1]
    open(LAUNCH + ".c", "w").write(c.replace("\\\\n", "\\n").replace("execv(", "execvp("))  # interpreters by name
    subprocess.run(["cc", "-O2", "-I", os.path.join(ROOT, "bench"), LAUNCH + ".c", "-o", LAUNCH], check=True)


def timed(cmd, n, stdin):
    native.check_all(cmd)
    with open(stdin, "rb") if stdin else open(os.devnull, "rb") as f:
        r = subprocess.run([LAUNCH, LAUNCH + ".out", *cmd, str(n) if n else "0"], stdin=f, stdout=subprocess.DEVNULL,
                           stderr=subprocess.PIPE)
    if r.returncode:
        return None
    t, kb = open(LAUNCH + ".out").read().split()[:2]  # and the energy
    return float(t), int(kb)


def load():
    return os.getloadavg()[0]


def input_label(task, mode):
    cfg = TASKS[task]
    size, source = ("full", "input") if mode == "compiled" else ("interp", "interp_input")
    return f"{task} {cfg[size] or 'fasta ' + str(cfg[source])}"


def measure(tasks, runs, only=None):
    launcher()
    cmds = prepare(tasks)
    path = os.path.join(HERE, "results.json")
    res = json.load(open(path)) if os.path.exists(path) else {}
    for task in tasks:
        cfg = TASKS[task]
        before = load()
        r = {"date": time.strftime("%Y-%m-%d %H:%M"), "load_before": round(before, 1), "compiled": {}, "interp": {}}
        if only and task in res:  # keep the other kind's numbers and their date and load
            r = dict(res[task], **{only: {}, only + "_date": r["date"], only + "_load": [r["load_before"]]})
        for size, cols, inp, key in (("full", COMPILED_COLS, cfg.get("input"), "compiled"),
                                     ("interp", INTERP_COLS, cfg.get("interp_input"), "interp")):
            if only and key != only:
                continue
            r[key + "_label"] = input_label(task, key)
            stdin = input_file(inp)
            for col in cols:
                if not cmds[task].get(col):
                    continue
                best, n = None, 0
                for _ in range(runs):
                    x = timed(cmds[task][col], cfg[size], stdin)
                    if x is None:
                        best = None
                        break
                    n += 1
                    best = x if best is None else (min(best[0], x[0]), min(best[1], x[1]))
                    if best[0] > 30.0 or best[0] > 3.0 and n >= 3:
                        break  # a run this long is measured once, or three times (noted in the README)
                if best:
                    r[key][col] = {"s": round(best[0], 4), "mb": round(best[1] / 1024, 1), "runs": n}
                print(task, key, col, best, flush=True)
        if only and task in res:
            r[only + "_load"].append(round(load(), 1))
        else:
            r["load_after"] = round(load(), 1)
        res[task] = r
        json.dump(res, open(path, "w"), indent=1)


def verdict(fledge, others, tol=0.03):
    """win, tie or loss of a Fledge value against the best of the other columns (lower is better)"""
    if fledge is None or not others:
        return None
    best = min(others)
    if abs(fledge - best) <= tol * max(fledge, best):
        return "tie"
    return "win" if fledge < best else "loss"


def table(rows, cols, what):
    sys.path.insert(0, os.path.join(ROOT, "bench"))
    from marks import mark_row
    have = [c for c in cols if any(c in v for _, v in rows)]
    out = ["| | " + " | ".join(have) + " |", "|---|" + "---:|" * len(have)]
    for name, v in rows:
        cells = [f"{v[c][what]:.3g}" if c in v else "–" for c in have]
        out.append(f"| {name} | " + " | ".join(mark_row(cells)) + " |")
    return "\n".join(out)


def tables():
    """the results part of README.md, and the summary of wins, ties and losses in results.json"""
    res = json.load(open(os.path.join(HERE, "results.json")))
    order = [t for t in TASKS if t in res]
    label = {t: res[t].get("compiled_label", input_label(t, "compiled")) for t in order}
    ilabel = {t: res[t].get("interp_label", input_label(t, "interp")) for t in order}
    loads = [res[t]["load_before"] for t in order] + [res[t]["load_after"] for t in order]
    dates = sorted(res[t]["date"] for t in order)
    cap = f"M3 Ultra, macOS {platform.mac_ver()[0]}, {dates[0][:10]}, load {min(loads):.0f}-{max(loads):.0f}, best of 5"
    summary = {}
    parts = []
    for key, cols, lab, title, fl in (("compiled", COMPILED_COLS, label, "compiled", "Fledge release"),
                                      ("interp", INTERP_COLS, ilabel, "interpreters", "Fledge interp")):
        rows = [(lab[t], res[t][key]) for t in order if res[t][key]]
        if not rows:
            parts.append(f"### {title}\n\nNot measured yet.\n")
            continue
        for what, unit, name in (("s", " s", "run time, seconds"), ("mb", " MB", "peak memory, MB")):
            chart = f"public-clbg-{key}-{'time' if what == 's' else 'memory'}"
            parts.append(f"### {title}: {name}\n\n<!-- chart: {chart} unit=\"{unit}\" title=\"Benchmarks Game, {title}: {name}\" caption=\"{cap}\" -->\n\n" + table(rows, cols, what) + "\n")
            counts = {"win": [], "tie": [], "loss": []}
            for t in order:
                v = res[t][key]
                others = [v[c][what] for c in cols if c in v and not c.startswith("Fledge")]
                r = verdict(v.get(fl, {}).get(what), others)
                if r:
                    best = min((c for c in cols if c in v and not c.startswith("Fledge")), key=lambda c: v[c][what])
                    counts[r].append(f"{t} ({v[fl][what]:.3g} vs {best} {v[best][what]:.3g})")
            summary[f"{key} {what}"] = counts
    json.dump(summary, open(os.path.join(HERE, "summary.json"), "w"), indent=1)
    loads_txt = "\n".join(f"| {t} | {res[t]['date']} | {res[t]['load_before']} | {res[t]['load_after']} |" for t in order)
    loads_txt += "".join(f"\n| {t}, interpreters | {res[t]['interp_date']} | {res[t]['interp_load'][0]} | {res[t]['interp_load'][1]} |"
                         for t in order if "interp_date" in res[t])
    text = "\n".join(parts) + "\n### System load during the runs\n\n| task | started | load before | load after |\n|---|---|---:|---:|\n" + loads_txt + "\n"
    readme = os.path.join(HERE, "README.md")
    r = open(readme).read()
    a, b = r.index("<!-- results -->") + len("<!-- results -->"), r.index("<!-- /results -->")
    open(readme, "w").write(r[:a] + "\n\n" + text + "\n" + r[b:])
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "marks.py"), readme], check=True)
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "charts.py"), readme], check=True)
    for k, v in summary.items():
        print(k, {x: len(y) for x, y in v.items()}, "losses:", "; ".join(v["loss"]))


if __name__ == "__main__":
    a = sys.argv[1:]
    if a and a[0] == "select":
        langs = [x for x in a[1:] if x in EXT] or COMPILED + MANAGED + SCRIPT
        tasks = [x for x in a[1:] if x in TASKS] or list(TASKS)
        select(langs, tasks)
    elif a and a[0] == "verify":
        sys.exit(0 if verify([x for x in a[1:] if x in TASKS] or list(TASKS), "--small" in a) else 1)
    elif a and a[0] == "measure":
        runs = int(next((x for x in a[1:] if x.isdigit()), 5))
        measure([x for x in a[1:] if x in TASKS] or list(TASKS), runs, next((x for x in a[1:] if x in ("compiled", "interp")), None))
    elif a and a[0] == "tables":
        tables()
    else:
        print(__doc__)
