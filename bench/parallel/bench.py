#!/usr/bin/env python3
"""Multithreaded benchmarks: the same parallel workloads in Fledge and other languages, each with its own idiomatic
parallelism, timed at 1, 4, 8, 16 and 28 threads. See README.md for the workloads and the rules.

  bench.py check [WORKLOAD...] [--lang L...]     build, run at the check size, compare with ref.py (no timing)
  bench.py build [WORKLOAD...] [--lang L...]     build only (run this through `job`, not `job --bench`)
  bench.py measure WORKLOAD [--table compiled|scripting] [--runs 3] [--threads 1,4,8,16,28] [--lang L...]
                                                 time it (run through `job --bench`), write results/WORKLOAD.json
  bench.py tables                                README tables and charts from results/*.json

Languages (--lang): the column names of COMPILED and SCRIPTING, or their short keys (fledge, c, cpp, rust, go,
java, kotlin, csharp, swift, zig, node, bun, python, php, lua). Build output goes to target/parallel/.
"""
import importlib.util, json, os, platform, re, shutil, signal, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
OUT = os.path.join(ROOT, "target", "parallel")
BREW = "/opt/homebrew/opt"
JAVA = os.path.join(BREW, "openjdk@27", "bin")
PYTHON = shutil.which("python3.15") or os.path.join(BREW, "python@3.15", "bin", "python3.15")
THREADS = [1, 4, 8, 16, 28]
sys.path.insert(0, os.path.join(ROOT, "bench"))
from marks import TOL, mark_row, ties  # noqa: E402
from samples import record  # noqa: E402

# full: the compiled table; small: the scripting table; check: quick correctness size (ref.py computes it)
OWN = {
    "psum": dict(full=20_000_000, small=1_000_000, check=1000, what="sum of the Collatz steps of 1..n"),
    "pmap": dict(full=100_000_000, small=10_000_000, check=1000, what="n slots of floor(sqrt(i)), then their sum"),
    "pipe": dict(full=2_000_000, small=200_000, check=1000, what="producer -> THREADS workers -> collector over channels"),
    "ptree": dict(full=20, small=16, check=4, what="10 binary trees of depth n, fork-join build and count"),
    "psort": dict(full=50_000_000, small=5_000_000, check=1000, what="parallel sort of n 31-bit numbers (with 1 to 3 threads Fledge sorts through a second array and takes twice the memory of the table above)"),
    "wcount": dict(full=50_000_000, small=5_000_000, check=1000, what="word count of a file of n words"),
    "utree": dict(full=22, small=16, check=12, what="irregular task tree of depth n (work stealing)"),
}
CLBG = {  # Benchmarks Game tasks with multi-core programs; sizes of bench/public/clbg
    "mandelbrot": dict(full=16000, small=1000),
    "spectralnorm": dict(full=5500, small=1000),
    "binarytrees": dict(full=21, small=16),
    "fannkuchredux": dict(full=12, small=10),
    "knucleotide": dict(full=0, small=0, input=25_000_000, small_input=2_500_000),
    "regexredux": dict(full=0, small=0, input=5_000_000, small_input=500_000),
}
WORKLOADS = list(OWN) + list(CLBG) + ["http"]

COMPILED = ["Fledge release", "Fledge fast", "C", "C++", "Rust", "Go", "Java", "Kotlin", "C#", "Swift", "Zig"]
SCRIPTING = ["Fledge interp", "Fledge run", "Node.js", "Bun", "Python", "PHP", "Lua"]
KEY = {"fledge": "Fledge release", "c": "C", "cpp": "C++", "rust": "Rust", "go": "Go", "java": "Java", "kotlin": "Kotlin",
       "csharp": "C#", "swift": "Swift", "zig": "Zig", "node": "Node.js", "bun": "Bun", "python": "Python", "php": "PHP",
       "lua": "Lua"}
# what each column uses for parallelism (README)
HOW = {"Fledge release": "`parallel for`, `parallel { }`, `spawn`, channels; `fledge build --release`",
       "Fledge fast": "the same, `fledge build`", "Fledge interp": "the same, `fledge run --interpret`",
       "Fledge run": "the same, `fledge run` (JIT, compile time included)",
       "C": "OpenMP (Homebrew libomp) and pthreads, clang -O3", "C++": "oneTBB (Homebrew tbb), clang++ -O3",
       "Rust": "rayon, crossbeam, std::thread", "Go": "goroutines, channels, sync", "Java": "parallel streams, ForkJoin, virtual threads (OpenJDK 27)",
       "Kotlin": "coroutines (kotlinx.coroutines) on the JVM", "C#": "Parallel.For, Tasks, Channels (.NET 10)",
       "Swift": "structured concurrency (TaskGroup), Dispatch", "Zig": "std.Thread, Thread.Pool, WaitGroup",
       "Node.js": "worker_threads, SharedArrayBuffer", "Bun": "Workers (the Node.js program)",
       "Python": "multiprocessing (CPython 3.15, GIL)", "PHP": "pcntl_fork + sockets (no `parallel` extension here)",
       "Lua": "n/a: no lanes installed"}


def env_for(t):
    """environment of a run with t threads: our THREADS plus every language's own knob"""
    e = dict(os.environ)
    for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
        e.pop(k, None)
    s = str(t)
    e.update(THREADS=s, FLEDGE_THREADS=s, FLEDGE_HTTP_THREADS=s, RAYON_NUM_THREADS=s, OMP_NUM_THREADS=s, GOMAXPROCS=s,
             DOTNET_PROCESSOR_COUNT=s, PYTHON_CPU_COUNT=s, TBB_NUM_THREADS=s)
    e["NODE_OPTIONS"] = f"--require {os.path.join(HERE, 'cpus.cjs')}"  # os.cpus() of size THREADS for the CLBG programs
    return e


def sh(cmd, cwd=None, env=None, quiet=False):
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd, env=env)
    if r.returncode:
        if quiet:
            return None
        sys.exit(f"build failed: {' '.join(cmd)}\n{r.stdout[-2000:]}{r.stderr[-4000:]}")
    return r.stdout


# ---------------------------------------------------------------- own workloads: sources and builds

def src_of(col, w):
    """source file of a workload in a column, or None"""
    cap = w.capitalize()
    p = {"Fledge release": f"fledge/{w}.fdg", "Fledge fast": f"fledge/{w}.fdg", "Fledge interp": f"fledge/{w}.fdg",
         "Fledge run": f"fledge/{w}.fdg", "C": f"c/{w}.c", "C++": f"cpp/{w}.cpp", "Rust": f"rust/src/bin/{w}.rs",
         "Go": f"go/{w}.go", "Java": f"java/{cap}.java", "Kotlin": f"kotlin/{w}.kt", "C#": f"csharp/{cap}.cs",
         "Swift": f"swift/{w}.swift", "Zig": f"zig/{w}.zig", "Node.js": f"js/{w}.mjs", "Bun": f"js/{w}.mjs",
         "Python": f"python/{w}.py", "PHP": f"php/{w}.php", "Lua": f"lua/{w}.lua"}[col]
    if col == "Bun" and os.path.exists(os.path.join(HERE, f"bun/{w}.mjs")):
        p = f"bun/{w}.mjs"
    p = os.path.join(HERE, p)
    return p if os.path.exists(p) else None


def kotlin_libs():
    """kotlinx-coroutines-core-jvm from the local Maven repository (mvn dependency:get fetches it once)"""
    m2 = os.path.expanduser("~/.m2/repository/org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm")
    vs = sorted(os.listdir(m2)) if os.path.isdir(m2) else []
    if not vs:
        return None
    return os.path.join(m2, vs[-1], f"kotlinx-coroutines-core-jvm-{vs[-1]}.jar")


def kotlin_stdlib():
    k = os.path.realpath(shutil.which("kotlinc") or "")
    lib = os.path.join(os.path.dirname(os.path.dirname(k)), "lib", "kotlin-stdlib.jar")
    return lib if os.path.exists(lib) else os.path.join(os.path.dirname(os.path.dirname(k)), "libexec", "lib", "kotlin-stdlib.jar")


def recipe(col, w, t=None):
    """(build commands, run command without the size argument) of an own workload, or None"""
    src = src_of(col, w)
    if not src:
        return None
    os.makedirs(OUT, exist_ok=True)
    exe = os.path.join(OUT, f"{w}.{re.sub(r'[^a-z+#]', '', col.lower())}")
    tc = str(t or 28)
    if col in ("Fledge release", "Fledge fast"):
        flags = ["--release", "--native"] if col == "Fledge release" else []
        return [[FLEDGE, "build", *flags, src, "-o", exe]], [exe]
    if col == "Fledge interp":
        return [], [FLEDGE, "run", "--interpret", src]
    if col == "Fledge run":
        return [], [FLEDGE, "run", src]
    if col == "C":
        return [["clang", "-O3", "-mcpu=native", "-Xclang", "-fopenmp", f"-I{BREW}/libomp/include", src, "-o", exe,
                 f"-L{BREW}/libomp/lib", "-lomp", "-lpthread", "-lm"]], [exe]
    if col == "C++":
        return [["clang++", "-std=c++20", "-O3", "-mcpu=native", f"-I{BREW}/tbb/include", src, "-o", exe,
                 f"-L{BREW}/tbb/lib", "-ltbb", f"-Wl,-rpath,{BREW}/tbb/lib", "-lpthread"]], [exe]
    if col == "Rust":
        d = os.path.join(HERE, "rust")
        return [["cargo", "build", "--release", "-q", "--manifest-path", os.path.join(d, "Cargo.toml"), "--bin", w, "--target-dir", os.path.join(OUT, "cargo")]], \
            [os.path.join(OUT, "cargo", "release", w)]
    if col == "Go":
        return [["go", "build", "-o", exe, src]], [exe]
    if col == "Java":
        d = exe + ".classes"
        return [[os.path.join(JAVA, "javac"), "-proc:none", "-d", d, src]], \
            [os.path.join(JAVA, "java"), *jvm_threads(t), "-Xss64m", "-cp", d, w.capitalize()]
    if col == "Kotlin":
        lib = kotlin_libs()
        jar = exe + ".jar"
        if not lib:
            return None
        return [["kotlinc", "-nowarn", "-jvm-target", "25", "-cp", lib, src, "-d", jar]], \
            [os.path.join(JAVA, "java"), f"-XX:ActiveProcessorCount={tc}", "-Xss64m", "-cp",
             f"{jar}:{lib}:{kotlin_stdlib()}", w.capitalize() + "Kt"]
    if col == "C#":
        d = os.path.join(HERE, "csharp")
        b = os.path.join(OUT, "csharp")
        return [["dotnet", "build", d, "-c", "Release", "-o", b, "--nologo", "-v", "q"]], [os.path.join(b, "parallel"), w]
    if col == "Swift":
        return [["swiftc", "-O", "-wmo", src, "-o", exe]], [exe]
    if col == "Zig":
        return [["zig", "build-exe", "-OReleaseFast", f"-femit-bin={exe}", src,
                 f"--cache-dir", os.path.join(OUT, "zig-cache"), "--global-cache-dir", os.path.join(OUT, "zig-global")]], [exe]
    if col == "Node.js":
        return [], ["node", src]
    if col == "Bun":
        return [], ["bun", src]
    if col == "Python":
        return [], [PYTHON, src]
    if col == "PHP":
        # function JIT compiles the whole script when it is loaded, before the fork; the tracing JIT compiles and links
        # traces in the forked children at the same time in the shared JIT buffer and kills some with SIGILL here
        return [], ["php", "-dopcache.enable_cli=1", "-dopcache.jit=function", "-dopcache.jit_buffer_size=64M", src]
    if col == "Lua":
        return [], ["lua", src]
    return None


# ---------------------------------------------------------------- Benchmarks Game programs (bench/public/clbg)

def clbg_module():
    spec = importlib.util.spec_from_file_location("clbg", os.path.join(ROOT, "bench", "public", "clbg", "bench.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


CLBG_LANG = {"C": "gcc", "C++": "gpp", "Rust": "rust", "Go": "go", "Java": "javavm", "C#": "csharpcore", "Swift": "swift",
             "Node.js": "node", "Bun": "node", "Python": "python3", "PHP": "php", "Lua": "lua"}
# programs whose number of threads cannot be set from outside (they ask the OS for the cores): measured at 28 only
# (each was read for how it picks its threads: Swift's Dispatch and cooperative pool, PHP's /proc/cpuinfo that
# macOS lacks, GOMAXPROCS(4) or Pool(4) written in the program, two threads per core, a .NET pool that grows, a thread per tree depth, std::thread::hardware_concurrency, tokio_threadpool, or no threads at all)
FIXED = {(t, "swift") for t in CLBG} | {(t, "php") for t in CLBG} | {(t, "lua") for t in CLBG} | {
    ("mandelbrot", "go"), ("spectralnorm", "go"), ("fannkuchredux", "go"), ("mandelbrot", "gcc"), ("spectralnorm", "gpp"),
    ("mandelbrot", "javavm"), ("mandelbrot", "csharpcore"), ("mandelbrot", "python3"), ("spectralnorm", "python3"), ("binarytrees", "gcc"), ("binarytrees", "gpp"), ("binarytrees", "node"), ("regexredux", "gpp"),
    ("regexredux", "node"), ("regexredux", "javavm"), ("knucleotide", "rust"), ("knucleotide", "python3"),
    ("knucleotide", "node")}


# our own programs on Swift's cooperative pool, which always has a thread per core: fork-join cannot be limited
OWN_FIXED = {("ptree", "Swift"), ("psort", "Swift"), ("utree", "Swift")}


def fixed(w, col):
    """the number of threads of this column cannot be set: it is measured and shown at 28 only"""
    return (w, CLBG_LANG.get(col)) in FIXED if w in CLBG else (w, col) in OWN_FIXED


def jvm_threads(t):
    """a parallel stream runs on the common pool and on its caller: with one processor the pool still gets a worker,
    which makes two threads, so a run with 1 thread needs an empty pool"""
    return [f"-XX:ActiveProcessorCount={t or 28}"] + (
        ["-Djava.util.concurrent.ForkJoinPool.common.parallelism=0"] if t == 1 else [])


def clbg_recipe(col, task, t=None):
    """(build commands, run command, source) of a published program or a Fledge port"""
    m = clbg_module()
    if col.startswith("Fledge"):
        # the port with vectors (use simd) where there is one; fannkuch-redux's only in release builds, as Cranelift
        # keeps a u8x16 as 16 numbers (the plain port is 3.6 times faster there)
        src = os.path.join(ROOT, "bench", "public", "clbg", "fdg", task + "-simd.fdg")
        if not os.path.exists(src) or (task == "fannkuchredux" and col != "Fledge release"):
            src = os.path.join(ROOT, "bench", "public", "clbg", "fdg", task + ".fdg")
        exe = os.path.join(OUT, f"clbg-{task}.{col.split()[1]}")
        if col == "Fledge release":
            return [[FLEDGE, "build", "--release", "--native", src, "-o", exe]], [exe], src
        if col == "Fledge fast":
            return [[FLEDGE, "build", src, "-o", exe]], [exe], src
        return [], [FLEDGE, "run", *(["--interpret"] if col == "Fledge interp" else []), src], src
    lang = CLBG_LANG.get(col)
    p = m.programs().get(task, {}).get(lang) if lang else None
    if not p or not p.get("id"):
        return None
    src = os.path.join(m.PROGS, task, p["file"])
    os.makedirs(m.OUT, exist_ok=True)
    out = os.path.join(m.OUT, f"{task}.{lang}-{p['id']}")
    builds = m.build(task, lang, p["id"], src, out, p["make"]) or []
    cmd = m.interpreter_cmd(lang, src, out, p["run"])
    if col == "Python":
        cmd = [PYTHON, *cmd[1:]]
    if col == "Bun":
        cmd = ["bun", "--preload", os.path.join(HERE, "cpus.cjs"), *[x for x in cmd[1:] if not x.startswith("--")]]
    if col == "Java":
        cmd = [cmd[0], *jvm_threads(t), *cmd[1:]]
    if col == "PHP":  # as in recipe(): the tracing JIT kills forked children with SIGILL now and then
        cmd = [x.replace("jit=tracing", "jit=function") for x in cmd]
    return builds, cmd, src


def clbg_args(task, table):
    """(arguments, stdin file) of a task at the size of a table"""
    c = CLBG[task]
    n = c["full"] if table == "compiled" else c["small"]
    inp = c.get("input") if table == "compiled" else c.get("small_input")
    stdin = None
    if inp:
        m = clbg_module()
        f = m.programs()["fasta"]["gcc"]
        exe = os.path.join(m.OUT, f"fasta.gcc-{f['id']}")
        if not os.path.exists(exe):  # the inputs are the output of the published C fasta program
            for b in m.build("fasta", "gcc", f["id"], os.path.join(m.PROGS, "fasta", f["file"]), exe, f["make"]):
                sh(b)
        stdin = m.input_file(inp)
    return [str(n)], stdin


# ---------------------------------------------------------------- the word file of wcount

def words_file(n):
    f = os.path.join(OUT, f"words-{n}.txt")
    if not os.path.exists(f):
        os.makedirs(OUT, exist_ok=True)
        sh([sys.executable, os.path.join(HERE, "ref.py"), "words", str(n), f + ".part"])
        os.rename(f + ".part", f)
    return f


def own_args(w, size):
    return [words_file(size)] if w == "wcount" else [str(size)]


# ---------------------------------------------------------------- running

def killpg(pid):
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def once(cmd, env, stdin=None, timeout=300):
    """seconds, peak memory (MB, the largest process: wait4 of the started one; see README) and output"""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err, \
            (open(stdin, "rb") if stdin else open(os.devnull, "rb")) as inp:
        t = time.perf_counter()
        # own process group: a timeout or a finished run kills every worker process it left behind
        p = subprocess.Popen(cmd, stdin=inp, stdout=out, stderr=err, env=env, start_new_session=True)
        timer = threading.Timer(timeout, lambda: killpg(p.pid))
        timer.start()
        _, status, ru = os.wait4(p.pid, 0)
        s = time.perf_counter() - t
        timer.cancel()
        killpg(p.pid)
        code = os.waitstatus_to_exitcode(status)
        out.seek(0)
        err.seek(0)
        o = out.read()
        if code:
            return None, None, None, err.read().decode(errors="replace")[-1500:]
        kb = ru.ru_maxrss / (1024 if platform.system() == "Darwin" else 1)
        return s, kb / 1024, o, None


def text(o):
    return o.decode(errors="replace").strip() if isinstance(o, bytes) else o


def columns(table, only):
    cols = COMPILED if table == "compiled" else SCRIPTING
    if only:
        want = {KEY.get(x, x) for x in only} | ({"Fledge fast", "Fledge interp", "Fledge run"} if "fledge" in only else set())
        cols = [c for c in cols if c in want]
    return cols


def prepare(w, cols, t=None):
    """build every column of workload w; {col: (run command, source)}"""
    have = {}
    for col in cols:
        r = clbg_recipe(col, w, t) if w in CLBG else recipe(col, w, t)
        if r is None:
            continue
        builds, cmd = r[0], r[1]
        src = r[2] if w in CLBG else src_of(col, w)
        ok = True
        for b in builds:
            if sh(b, cwd=HERE, quiet=True) is None:
                r2 = subprocess.run(b, capture_output=True, text=True, cwd=HERE)
                print(f"BUILD FAILED {w} {col}: {' '.join(b)}\n{(r2.stdout + r2.stderr)[-1500:]}", flush=True)
                ok = False
                break
        if ok:
            have[col] = (cmd, src)
    return have


def check(ws, only):
    """build and run every column at the check size; compare with ref.py"""
    bad = 0
    for w in ws:
        if w in CLBG or w == "http":
            print(f"{w}: checked by bench/public/clbg/bench.py verify / http.py")
            continue
        size = OWN[w]["check"]
        args = own_args(w, size)
        want = sh([sys.executable, os.path.join(HERE, "ref.py"), w, *args]).strip()
        for table in ("compiled", "scripting"):
            for col, (cmd, _) in prepare(w, columns(table, only)).items():
                for t in (1, 4):
                    if col in ("Java", "Kotlin"):
                        cmd = recipe(col, w, t)[1]
                    s, mb, o, err = once(cmd + args, env_for(t), timeout=300)
                    got = text(o) if o is not None else None
                    if got != want:
                        bad += 1
                        print(f"FAIL {w} {col} threads={t}: got {got!r} want {want!r} {err or ''}", flush=True)
                        break
                else:
                    print(f"ok {w} {col}", flush=True)
    print("all agree" if not bad else f"{bad} FAILED")
    return bad == 0


def measure(w, table, runs, threads, only):
    cols = columns(table, only)
    if w in CLBG:
        args, stdin = clbg_args(w, table)
    else:
        args, stdin = own_args(w, OWN[w]["full" if table == "compiled" else "small"]), None
    built = prepare(w, cols)
    path = os.path.join(HERE, "results", f"{w}.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    res = json.load(open(path)) if os.path.exists(path) else {}
    r = res.setdefault(table, {})
    meta = {"date": time.strftime("%Y-%m-%d %H:%M"), "load_before": round(os.getloadavg()[0], 1), "runs": runs,
            "args": args if w != "wcount" else [f"{OWN[w]['full' if table == 'compiled' else 'small']} words"],
            "input": os.path.basename(stdin) if stdin else None}
    outs = {}
    for col in built:
        r.setdefault(col, {"s": {}, "mb": {}, "src": None})
    for t in threads:
        best = {}
        for i in range(runs + 1):  # first launch of each column is a check only
            for col in built:
                if (i == 0 and col in outs) or (fixed(w, col) and t != 28):
                    continue
                cmd = clbg_recipe(col, w, t)[1] if (w in CLBG and col == "Java") else built[col][0]
                if col in ("Java", "Kotlin") and w not in CLBG:
                    cmd = recipe(col, w, t)[1]
                s, mb, o, err = once(cmd + args, env_for(t), stdin)
                if s is None:
                    print(f"FAILED {w} {col} threads={t}: {err}", flush=True)
                    best[col] = None
                    continue
                if col in best and best[col] is None:
                    continue
                o = text(o) if w not in ("mandelbrot",) else o
                record(outs, col, o, w)
                if i == 0:
                    continue
                b = best.get(col)
                best[col] = (s, mb) if b is None else (min(b[0], s), min(b[1], mb))
        for col, b in best.items():
            if b:
                r[col]["s"][str(t)] = round(b[0], 4)
                r[col]["mb"][str(t)] = round(b[1], 1)
            else:
                r[col]["s"].pop(str(t), None)
                r[col]["mb"].pop(str(t), None)
        print(f"{w} {table} threads={t}: " + ", ".join(f"{c} {b[0]:.3g}" for c, b in best.items() if b), flush=True)
    ref = next(iter(outs.values()), None)
    for col, o in outs.items():
        if o != ref:
            print(f"OUTPUT DIFFERS {w} {col}: {str(o)[:200]!r} vs {str(ref)[:200]!r}", flush=True)
            r[col]["differs"] = True
        else:
            r[col].pop("differs", None)
        r[col]["src"] = os.path.relpath(built[col][1], ROOT)
    meta["load_after"] = round(os.getloadavg()[0], 1)
    if only or threads != THREADS:  # a partial re-run keeps the date and load of the full one and is noted
        old = res.setdefault("meta", {}).setdefault(table, meta)
        old.setdefault("again", []).append(f"{', '.join(built)} at {', '.join(map(str, threads))}: {meta['date']}, load {meta['load_before']}")
    else:
        res.setdefault("meta", {})[table] = meta
    json.dump(res, open(path, "w"), indent=1)


# ---------------------------------------------------------------- tables

def tokens(path):
    """rough tokens of a source: words, numbers and each other character, without comments"""
    t = open(path, errors="replace").read()
    t = re.sub(r"/\*.*?\*/", "", t, flags=re.S)
    t = re.sub(r'"""(?:.|\n)*?"""', "", t) if path.endswith(".py") or ".python" in path else t
    mark = "#" if path.endswith((".py", ".rb")) or ".python" in path or ".ruby" in path else \
        "--" if path.endswith(".lua") or ".lua" in path else "//"
    lines = [l for l in t.splitlines() if l.strip() and not l.strip().startswith(mark) and l.strip() != "<?php"]
    return len(re.findall(r"[A-Za-z_][A-Za-z_0-9]*|\d+|\S", "\n".join(lines)))


def md_table(rows, cols, fmt, higher=False):
    have = [c for c in cols if any(c in v for _, v in rows)]
    out = ["| | " + " | ".join(have) + " |", "|---|" + "---:|" * len(have)]
    for name, v in rows:
        cells = [fmt(v[c]) if v.get(c) is not None else "–" for c in have]
        out.append(f"| {name} | " + " | ".join(mark_row(cells, higher_better=higher)) + " |")
    return "\n".join(out)


def num(x):
    return f"{x:.3g}" if x < 1000 else f"{x:.0f}"


def caption(meta):
    from summary import date_span, parallel_dates
    timing = [parallel_dates(m) for m in meta]
    loads = [n for _, ns, _ in timing for n in ns]
    dates = [d for ds, _, _ in timing for d in ds]
    return (f"Apple M3 Ultra (20P+8E), macOS {platform.mac_ver()[0]}, {date_span(dates)}, load {min(loads):.0f}-{max(loads):.0f}"
            f", best of {meta[0].get('runs', 3)}")


def tables():
    import curves
    res = {w: json.load(open(os.path.join(HERE, "results", f"{w}.json")))
           for w in WORKLOADS if os.path.exists(os.path.join(HERE, "results", f"{w}.json"))}
    for w, r in res.items():  # older runs also have these programs at other limits, which they ignored
        for table in ("compiled", "scripting"):
            for col, v in r.get(table, {}).items():
                if fixed(w, col):
                    v["s"], v["mb"] = ({k: x for k, x in v[f].items() if k == "28"} for f in ("s", "mb"))
                # the first runs of Java at 1 thread used two threads (see jvm_threads): left out until run again
                if w in OWN and col == "Java" and not any(x.startswith("Java at 1:") for x in r["meta"][table].get("again", [])):
                    v["s"].pop("1", None)
                    v["mb"].pop("1", None)
                    r["meta"][table]["no_java_1"] = True
    parts = []
    summary = {}
    for table, cols in (("compiled", COMPILED), ("scripting", SCRIPTING)):
        ws = [w for w in WORKLOADS if table in res.get(w, {})]
        if not ws:
            continue
        parts.append(f"## {'Compiled languages' if table == 'compiled' else 'Scripting languages'}\n")
        higher = {"http"}
        # time at 28 threads, all workloads; then 1 thread; memory at 28; tokens
        meta = [res[w]["meta"][table] for w in ws]
        cap = caption(meta)
        for t, label in (("28", "28 threads"), ("1", "1 thread")):
            rows = [(f"{w} {size_label(w, table)}", {c: v["s"].get(t) for c, v in res[w][table].items() if c in cols and not v.get("differs")})
                    for w in ws if w not in higher]
            parts.append(f"### Run time at {label}, seconds\n\n<!-- chart: parallel-{table}-time-{t} unit=\" s\" "
                         f"title=\"{table}: run time at {label}, s\" caption=\"{cap}\" -->\n\n" + md_table(rows, cols, num) + "\n")
        rows = [(f"{w} {size_label(w, table)}", {c: speedup(v) for c, v in res[w][table].items() if c in cols and speedup(v)})
                for w in ws if w not in higher]
        parts.append(f"### Speedup, 28 threads over 1 thread (higher is better)\n\n<!-- chart: parallel-{table}-speedup unit=\"x\" "
                     f"title=\"{table}: speedup 28 over 1 thread\" caption=\"{cap}\" higher -->\n\n" +
                     md_table(rows, cols, lambda x: f"{x:.1f}", higher=True) + "\n")
        rows = [(w, {c: v["mb"].get("28") for c, v in res[w][table].items() if c in cols}) for w in ws]
        parts.append(f"### Peak memory at 28 threads, MB\n\n<!-- chart: parallel-{table}-memory unit=\" MB\" "
                     f"title=\"{table}: peak memory at 28 threads, MB\" caption=\"{cap}\" -->\n\n" +
                     md_table(rows, cols, lambda x: f"{x:.1f}") + "\n")
        rows = [(w, {c: tokens(os.path.join(ROOT, v["src"])) for c, v in res[w][table].items() if c in cols and v.get("src")
                     and c not in ("Fledge fast", "Fledge interp", "Fledge run", "Bun")}) for w in ws]
        parts.append(f"### Size of the source, tokens\n\n<!-- chart: parallel-{table}-tokens unit=\"\" "
                     f"title=\"{table}: tokens of the source\" caption=\"{cap}\" -->\n\n" + md_table(rows, cols, lambda x: f"{x:.0f}") + "\n")
        parts.append(f"### Per workload: run time by threads\n")
        for w in ws:
            v = res[w][table]
            m = res[w]["meta"][table]
            h = w in higher
            unit = " req/s" if h else " s"
            rows = [(f"{t} threads" if t > 1 else "1 thread", {c: v[c]["s"].get(str(t)) for c in v if c in cols})
                    for t in THREADS]
            img = f"parallel-{table}-{w}-speedup"
            curves.write(os.path.join(ROOT, "bench", "charts", img + ".svg"), f"{w}: speedup over 1 thread ({table})",
                         {c: {int(k): x for k, x in v[c]["s"].items()} for c in cols if c in v and not v[c].get("differs")},
                         THREADS, caption(m and [m]), higher=h)
            diff = [c for c in cols if c in v and v[c].get("differs")]
            note = f" Output differs (left out): {', '.join(diff)}." if diff else ""
            stuck = [c for c in cols if c in v and fixed(w, c)]
            if stuck:
                note += (f" Ignores the thread limit (one thread or a number of its own), so only shown in the last row: "
                         f"{', '.join(stuck)}.")
            if m.get("no_java_1"):
                note += " Java at 1 thread is left out until it is measured again: its first run used two threads."
            failed = [c for c in cols if c in v and not v[c]["s"]]
            if failed:
                note += f" Failed or timed out: {', '.join(failed)}."
            if m.get("again"):
                note += f" Measured again: {'; '.join(m['again'])}."
            parts.append(f"#### {w} {size_label(w, table)}\n\n{(OWN.get(w) or {}).get('what', CLBG_WHAT.get(w, ''))}. "
                         f"Load {m.get('load_before')}–{m.get('load_after')}, {m.get('date')}.{note}\n\n"
                         f"![speedup](../charts/{img}.svg)\n\n" + md_table(rows, cols, num, higher=h) + "\n")
        # Fledge losses for QUEUE.md
        fl = "Fledge release" if table == "compiled" else "Fledge interp"
        for w in ws:
            v = res[w][table]
            for t in ("1", "28"):
                f = v.get(fl, {}).get("s", {}).get(t)
                others = {c: x["s"].get(t) for c, x in v.items() if c in cols and not c.startswith("Fledge") and x["s"].get(t)
                          and not x.get("differs")}
                if f and others:
                    best = min(others, key=others.get) if w != "http" else max(others, key=others.get)
                    worse = f > others[best] if w != "http" else f < others[best]
                    if worse and not ties(f, others[best], TOL, w == "http"):
                        summary.setdefault(table, []).append(f"{w} @{t}: {fl} {num(f)} vs {best} {num(others[best])}")
    text_ = "\n".join(parts)
    readme = os.path.join(HERE, "README.md")
    r = open(readme).read()
    a, b = r.index("<!-- results -->") + len("<!-- results -->"), r.index("<!-- /results -->")
    open(readme, "w").write(r[:a] + "\n\n" + text_ + "\n" + r[b:])
    # Tables already have marks from mark_row. Draw their charts.
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "charts.py"), readme], check=True)
    short_table(res)
    json.dump(summary, open(os.path.join(HERE, "results", "losses.json"), "w"), indent=1)
    for k, v in summary.items():
        print(k, len(v), "losses:\n  " + "\n  ".join(v))


def short_table(res):
    """the short table in bench/README.md: compiled languages with the limit at 28 threads"""
    cols = [c for c in COMPILED if c != "Fledge fast"]
    rows = []
    for w in WORKLOADS:
        v = res.get(w, {}).get("compiled", {})
        if v and w != "http":
            rows.append((w, {c: v[c]["s"].get("28") for c in cols if c in v and not v[c].get("differs")}))
    path = os.path.join(ROOT, "bench", "README.md")
    r = open(path).read()
    a, b = "<!-- parallel -->", "<!-- /parallel -->"
    if a in r:
        i, j = r.index(a) + len(a), r.index(b)
        open(path, "w").write(r[:i] + "\n\n" + md_table(rows, cols, num) + "\n\n" + r[j:])


CLBG_WHAT = {"mandelbrot": "Benchmarks Game mandelbrot, published programs", "spectralnorm": "Benchmarks Game spectral-norm",
             "binarytrees": "Benchmarks Game binary-trees", "fannkuchredux": "Benchmarks Game fannkuch-redux",
             "knucleotide": "Benchmarks Game k-nucleotide", "regexredux": "Benchmarks Game regex-redux",
             "http": "HTTP server, GET / of 13 bytes, keep-alive, wrk load; requests per second"}


def size_label(w, table):
    if w in OWN:
        n = OWN[w]["full" if table == "compiled" else "small"]
        return f"{n:,}".replace(",", "_") if n > 100 else str(n)
    if w in CLBG:
        c = CLBG[w]
        return str(c["full" if table == "compiled" else "small"] or f"fasta {c['input' if table == 'compiled' else 'small_input']:,}".replace(",", "_"))
    return ""


def speedup(v):
    a, b = v["s"].get("1"), v["s"].get("28")
    return a / b if a and b else None


if __name__ == "__main__":
    a = sys.argv[1:]

    def opt(name, default):
        return a[a.index(name) + 1] if name in a else default
    only = []
    if "--lang" in a:
        i = a.index("--lang") + 1
        while i < len(a) and not a[i].startswith("--"):
            only.append(a[i])
            i += 1
    ws = [x for x in a[1:] if x in WORKLOADS]
    if not a:
        print(__doc__)
    elif a[0] == "check":
        sys.exit(0 if check(ws or list(OWN), only) else 1)
    elif a[0] == "build":
        for w in ws or WORKLOADS:
            if w == "http":
                if "http" in ws:  # only when asked for: its servers need wrk's machine and more tools
                    import http_bench
                    for table in ("compiled", "scripting"):
                        http_bench.build(columns(table, only))
                continue
            for table in ("compiled", "scripting"):
                prepare(w, columns(table, only))
    elif a[0] == "measure":
        th = [int(x) for x in opt("--threads", ",".join(map(str, THREADS))).split(",")]
        for w in ws:
            if w == "http":
                import http_bench
                http_bench.measure(opt("--table", "compiled"), int(opt("--runs", 1)), th, only)
            else:
                measure(w, opt("--table", "compiled"), int(opt("--runs", 3)), th, only)
    elif a[0] == "tables":
        sys.path.insert(0, HERE)
        tables()
    else:
        print(__doc__)
