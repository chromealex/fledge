#!/usr/bin/env python3
"""The Computer Language Benchmarks Game, ten tasks: Fledge ports next to the published programs.

Usage (from anywhere):
  bench.py select              pick, per task and language, the fastest published program that builds and gives
                               the official output here (macOS arm64), unchanged; writes programs.json and copies
                               the sources to programs/. Needs upstream/ (see README.md).
  bench.py verify              build everything, check every program against the official output (small n) and
                               every Fledge port against the C program at the measured n.
  bench.py measure [RUNS]      best of RUNS (5) per program at the official n; writes results.json
  bench.py tables              README tables and charts from results.json

Build output goes to target/public-clbg/ of the repository. Only standard compilers and interpreters are used.
"""
import csv, html, json, os, platform, re, shutil, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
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
            keep.append("-I" + os.path.join(UP, "include"))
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


def build(task, lang, pid, src, out):
    """commands that build src (a copy named as upstream expects) into out; None if the language needs no build"""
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
                    chosen.setdefault(task, {})[lang] = {"id": pid, "file": name, "published_s": secs,
                                                          "skipped": tried, "make": page(task, lang, pid)[0].splitlines()[0] if page(task, lang, pid)[0] else ""}
                    os.makedirs(os.path.join(PROGS, task), exist_ok=True)
                    shutil.copy(src, os.path.join(PROGS, task, name))
                    print(f"{task} {lang}: #{pid}" + (f"  (skipped {'; '.join(tried)})" if tried else ""), flush=True)
                    break
                tried.append(f"#{pid}: {why}")
            else:
                chosen.setdefault(task, {})[lang] = {"id": None, "skipped": tried}
                print(f"{task} {lang}: NONE ({'; '.join(tried)})", flush=True)
        json.dump(chosen, open(os.path.join(HERE, "programs.json"), "w"), indent=1)


if __name__ == "__main__":
    a = sys.argv[1:]
    if a and a[0] == "select":
        langs = [x for x in a[1:] if x in EXT] or COMPILED + MANAGED + SCRIPT
        tasks = [x for x in a[1:] if x in TASKS] or list(TASKS)
        select(langs, tasks)
    else:
        print(__doc__)
