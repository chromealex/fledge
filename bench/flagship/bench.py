#!/usr/bin/env python3
"""Measures logscope (bench/flagship) in Fledge and Rust: run time, peak memory, binary size, build times, source size.
Also the ports to C# (JIT and NativeAOT), Java, Kotlin and Go (cs/, java/, kt/, go/), built by bench/langs.py.

  python3 bench/flagship/bench.py [runs] [--skip-build-time] [--skip-run] [--no-langs]

--no-langs leaves the ports out. Java and Kotlin need the jars of bench/langs_jars.sh; columns whose toolchain is
missing are left out.

Makes bench/flagship/data/full with gen.py if it is missing (about 380 MB, not in git). Every run is checked to
print the same report as the Rust version. Runs of the different versions alternate, so a busy moment of the
machine hits all of them; the tables take the best of `runs` (default 5) for times and the median for memory.
Writes bench/flagship/results.json and prints the tables as Markdown.
"""
import atexit, signal
import json, os, platform, shutil, statistics, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import langs

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
DATA = os.path.join(HERE, "data", "full")
ARGS = ["--since", "2026-03-14T06"]
RUNS = int(next((a for a in sys.argv[1:] if a.isdigit()), "5"))
TMP = tempfile.mkdtemp(prefix="flagship-")
atexit.register(shutil.rmtree, TMP, ignore_errors=True)
for s in {signal.SIGTERM, getattr(signal, "SIGHUP", signal.SIGTERM)}:  # Windows has no SIGHUP
    signal.signal(s, lambda n, _: sys.exit(128 + n))  # so that the folder goes also after a kill
ENV = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)
# the ports: column -> source folder (bench/langs.py builds them)
PORTS = {"C#": "cs", "C# AOT": "cs", "Java": "java", "Kotlin": "kt", "Go": "go", "Swift": "swift", "Zig": "zig"}
# extra options of langs.build: Zig links SQLite and PCRE2 (Zig has no regex module; macOS regexec is not thread-safe)
BUILD = {"Zig": dict(zig_libs=("c", "sqlite3", "pcre2-8"), zig_flags=("-L/opt/homebrew/opt/pcre2/lib",))}
# how each port runs on one thread: environment, extra JVM flags
ONE = {"C#": ({"DOTNET_PROCESSOR_COUNT": "1"}, []), "C# AOT": ({"DOTNET_PROCESSOR_COUNT": "1"}, []),
       "Java": ({}, ["-XX:ActiveProcessorCount=1"]), "Kotlin": ({}, ["-XX:ActiveProcessorCount=1"]), "Go": ({"GOMAXPROCS": "1"}, []),
       "Swift": ({"LOGSCOPE_THREADS": "1"}, []), "Zig": ({"LOGSCOPE_THREADS": "1"}, [])}
SOURCES = {"C#": ["cs/Program.cs", "cs/logscope.csproj"], "Java": ["java/Main.java"], "Kotlin": ["kt/Main.kt"],
           "Go": ["go/main.go", "go/main_test.go", "go/go.mod"], "Swift": ["swift/main.swift"], "Zig": ["zig/main.zig"]}


def sh(cmd, cwd=None, env=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, env=env or ENV, capture_output=True, text=True)
    if check and r.returncode != 0:
        sys.exit(f"failed: {' '.join(cmd)}\n{r.stdout}\n{r.stderr}")
    return r


def timed(cmd, cwd=None, env=None):
    t = time.perf_counter()
    sh(cmd, cwd, env)
    return time.perf_counter() - t


def run(cmd, env=None):
    """seconds, peak memory in MB, output"""
    t = time.perf_counter()
    r = subprocess.run(["/usr/bin/time", "-l", *cmd], env=env or ENV, capture_output=True, text=True)
    s = time.perf_counter() - t
    if r.returncode != 0:
        sys.exit(f"failed: {' '.join(cmd)}\n{r.stderr[-2000:]}")
    rss = next(int(l.split()[0]) for l in r.stderr.splitlines() if "maximum resident set size" in l)
    return s, rss / 1e6, r.stdout


def load():
    return os.getloadavg()[0]


def builds():
    """the binaries, built in TMP"""
    fr, ff = os.path.join(TMP, "fdg-release"), os.path.join(TMP, "fdg-fast")
    src = os.path.join(HERE, "fdg", "logscope.fdg")
    sh([FLEDGE, "build", "--release", src, "-o", fr])
    sh([FLEDGE, "build", src, "-o", ff])
    rs = os.path.join(TMP, "rs")
    shutil.copytree(os.path.join(HERE, "rs"), rs, ignore=shutil.ignore_patterns("target"))
    sh(["cargo", "build", "--release", "--offline", "-q"], cwd=rs)
    return fr, ff, os.path.join(rs, "target", "release", "logscope"), rs


def jvm(cmd, flags=()):
    """a JVM command with flags after `java`; sqlite-jdbc loads its native library, which needs native access"""
    return [cmd[0], "--enable-native-access=ALL-UNNAMED", *flags, *cmd[1:]] if cmd[0] == langs.JAVA else cmd


def port_builds():
    """the ports, built in TMP: column -> langs.Built (with the time of a clean build)"""
    if "--no-langs" in sys.argv:
        return {}
    out = {}
    for col in langs.available(list(PORTS)):
        out[col] = langs.build(col, os.path.join(HERE, PORTS[col]), os.path.join(TMP, "port-" + col.replace(" ", "").replace("#", "s")), **BUILD.get(col, {}))
    return out


def run_times(fr, ff, rb, ports):
    one = {"FLEDGE_THREADS": "1", "RAYON_NUM_THREADS": "1"}
    src = os.path.join(HERE, "fdg", "logscope.fdg")
    cfgs = {
        "Fledge release": ([fr, DATA, *ARGS], {}),
        "Fledge release, 1 thread": ([fr, DATA, *ARGS], one),
        "Fledge fast": ([ff, DATA, *ARGS], {}),
        "Rust": ([rb, DATA, *ARGS], {}),
        "Rust, 1 thread": ([rb, DATA, *ARGS], one),
        "Fledge run (JIT)": ([FLEDGE, "run", src, DATA, *ARGS], {}),
        "Fledge interp": ([FLEDGE, "run", "--interpret", src, DATA, *ARGS], {}),
    }
    for col, b in ports.items():
        cfgs[col] = (jvm(b.cmd) + [DATA, *ARGS], {})
        env, flags = ONE[col]
        cfgs[col + ", 1 thread"] = (jvm(b.cmd, flags) + [DATA, *ARGS], env)
    ref = run([rb, DATA, *ARGS])[2]
    t, m, loads = {}, {}, []
    for _ in range(RUNS):
        for name, (cmd, env) in cfgs.items():
            loads.append(load())
            s, mb, out = run(cmd, dict(ENV, **env))
            if out != ref:
                sys.exit(f"{name}: the report differs from the one of Rust")
            t.setdefault(name, []).append(s)
            m.setdefault(name, []).append(mb)
    return {"time_s": {k: min(v) for k, v in t.items()}, "memory_mb": {k: statistics.median(v) for k, v in m.items()},
            "all_times": t, "load": [min(loads), max(loads)], "report_lines": ref.count("\n")}


def edit(path, n):
    """change one function: the text of the error in parse_ts"""
    s = open(path).read()
    if "bad time" not in s:  # Zig returns error.BadTime; it compiles the whole program again anyway
        open(path, "a").write(f"\n// edit {n}\n")
        return
    i = s.index("bad time")
    j = s.index(":", i)
    open(path, "w").write(s[:i] + f"bad time {n}" + s[j:])


def build_times(rs):
    fd = os.path.join(TMP, "fdg")
    os.makedirs(fd, exist_ok=True)
    fsrc = os.path.join(fd, "logscope.fdg")
    shutil.copy(os.path.join(HERE, "fdg", "logscope.fdg"), fsrc)
    rsrc = os.path.join(rs, "src", "main.rs")
    out = os.path.join(TMP, "x")
    cargo = ["cargo", "build", "--offline", "-q"]
    rows = {}
    loads = []

    def add(row, col, v):
        rows.setdefault(row, {}).setdefault(col, []).append(v)

    sh(cargo, cwd=rs)  # debug deps once
    for n in range(RUNS):
        loads.append(load())
        edit(fsrc, n)
        edit(rsrc, n)
        add("check only", "Fledge", timed([FLEDGE, "check", fsrc]))
        add("check only", "Rust", timed(["cargo", "check", "--offline", "-q"], cwd=rs))
        # fast or debug build, the program itself (Rust: dependencies already built)
        cache = os.path.join(TMP, f"cache{n}")
        add("fast / debug build, clean", "Fledge", timed([FLEDGE, "build", fsrc, "-o", out]))
        sh(["cargo", "clean", "-q", "-p", "logscope"], cwd=rs)
        add("fast / debug build, clean", "Rust", timed(cargo, cwd=rs))
        edit(fsrc, n + 100)
        edit(rsrc, n + 100)
        add("fast / debug build after a change of one function", "Fledge", timed([FLEDGE, "build", fsrc, "-o", out]))
        add("fast / debug build after a change of one function", "Rust", timed(cargo, cwd=rs))
        # release: Fledge with an empty cache, Rust from nothing (dependencies too) and with built dependencies
        env = dict(ENV, FLEDGE_CACHE=cache)
        add("release build, clean", "Fledge", timed([FLEDGE, "build", "--release", fsrc, "-o", out], env=env))
        shutil.rmtree(os.path.join(rs, "target", "release"), ignore_errors=True)
        add("release build, clean", "Rust", timed([*cargo, "--release"], cwd=rs))
        sh(["cargo", "clean", "-q", "--release", "-p", "logscope"], cwd=rs)
        add("release build, clean, dependencies already built", "Fledge", rows["release build, clean"]["Fledge"][-1])
        add("release build, clean, dependencies already built", "Rust", timed([*cargo, "--release"], cwd=rs))
        edit(fsrc, n + 200)
        edit(rsrc, n + 200)
        add("release build after a change of one function", "Fledge", timed([FLEDGE, "build", "--release", fsrc, "-o", out], env=env))
        add("release build after a change of one function", "Rust", timed([*cargo, "--release"], cwd=rs))
        shutil.rmtree(cache, ignore_errors=True)
    port_build_times(add, loads)
    return {"build_s": {r: {c: min(v) for c, v in cols.items()} for r, cols in rows.items()}, "load": [min(loads), max(loads)]}


def port_build_times(add, loads):
    """Build times of the ports, in copies of their folders. Rows as for Fledge and Rust where the language has them:
    C# release = `dotnet publish -c Release` (C# AOT with NativeAOT), debug = `dotnet build`; NuGet packages come
    built, so "dependencies already built" is the clean build again. Java and Kotlin have one kind of build (javac /
    kotlinc of all files, then a .jar; libraries are .jar files). Go has one kind of build; "clean" starts with an
    empty build cache (go-sqlite3 compiles SQLite with cgo), the next row with a full one. The change of one function
    edits the text of the error in parse_ts, as for Fledge and Rust."""
    if "--no-langs" in sys.argv:
        return
    avail = langs.available(list(PORTS))
    for col in avail:
        src = os.path.join(TMP, "bt-" + PORTS[col] + ("-aot" if col == "C# AOT" else ""))
        shutil.rmtree(src, ignore_errors=True)
        shutil.copytree(os.path.join(HERE, PORTS[col]), src)
        main = os.path.join(src, SOURCES["C#" if col == "C# AOT" else col][0].split("/")[1])
        out = os.path.join(TMP, "bt-out-" + col.replace(" ", "").replace("#", "s"))
        cache = os.path.join(TMP, "bt-gocache")
        for n in range(RUNS):
            loads.append(load())
            if col in ("C#", "C# AOT"):
                aot = "-p:PublishAot=" + ("true" if col == "C# AOT" else "false")
                pub = ["dotnet", "publish", src, "-c", "Release", "-o", out, aot, "--nologo", "-v", "q"]
                if col == "C#":
                    for d in ("obj", "bin"):
                        shutil.rmtree(os.path.join(src, d), ignore_errors=True)
                    add("fast / debug build, clean", col, timed(["dotnet", "build", src, "--nologo", "-v", "q"], env=langs.ENV))
                    edit(main, n + 100)
                    add("fast / debug build after a change of one function", col, timed(["dotnet", "build", src, "--nologo", "-v", "q"], env=langs.ENV))
                for d in ("obj", "bin"):
                    shutil.rmtree(os.path.join(src, d), ignore_errors=True)
                t = timed(pub, env=langs.ENV)
                add("release build, clean", col, t)
                add("release build, clean, dependencies already built", col, t)
                edit(main, n + 200)
                add("release build after a change of one function", col, timed(pub, env=langs.ENV))
            elif col == "Go":
                env = dict(langs.ENV, GOCACHE=cache, GOFLAGS="-mod=mod")
                gob = ["go", "build", "-trimpath", "-o", os.path.join(out, "logscope"), "."]
                shutil.rmtree(cache, ignore_errors=True)
                add("release build, clean", col, timed(gob, cwd=src, env=env))
                edit(main, n + 100)
                add("release build, clean, dependencies already built", col, timed(gob, cwd=src, env=env))
                edit(main, n + 200)
                add("release build after a change of one function", col, timed(gob, cwd=src, env=env))
            else:  # Java, Kotlin, Swift (-O, whole module), Zig (ReleaseSafe): one kind of build, of all files
                b = lambda: langs.build(col, src, out, **BUILD.get(col, {})).seconds
                add("release build, clean", col, b())
                add("release build, clean, dependencies already built", col, b())
                edit(main, n + 200)
                add("release build after a change of one function", col, b())
        sh(["chmod", "-R", "u+w", cache], check=False)
        shutil.rmtree(cache, ignore_errors=True)
        langs.clean_dotnet(src, out)


def sizes(fr, ff, rb, ports):
    """bytes of the program; C# is its .dll files (without .NET), Java and Kotlin their .jar (without the JVM and the
    libraries; Kotlin with its runtime); C# AOT also needs libe_sqlite3.dylib next to it, which is not counted"""
    out = {}
    native = [("Fledge release", fr), ("Fledge fast", ff), ("Rust", rb)]
    native += [(c, b.cmd[0]) for c, b in ports.items() if c in ("C# AOT", "Go", "Swift", "Zig")]
    for name, p in native:
        s = os.path.join(TMP, "stripped")
        shutil.copy(p, s)
        sh(["strip", s])
        out[name] = {"as built": os.path.getsize(p), "stripped": os.path.getsize(s)}
    for c, b in ports.items():
        out.setdefault(c, {"as built": b.size})
    return out


def source():
    files = {"Fledge": [os.path.join(HERE, "fdg", "logscope.fdg")],
             "Rust": [os.path.join(HERE, "rs", "src", "main.rs"), os.path.join(HERE, "rs", "Cargo.toml")]}
    if "--no-langs" not in sys.argv:
        files.update({lang: [os.path.join(HERE, f) for f in fs] for lang, fs in SOURCES.items()})
    out = {}
    for lang, fs in files.items():
        r = sh(["node", os.path.join(ROOT, "bench", "tokens.cjs"), *fs])
        tok = sum(int(l.split()[1]) for l in r.stdout.splitlines())
        lines = sum(int(l.split()[2]) for l in r.stdout.splitlines())
        out[lang] = {"tokens": tok, "lines": lines, "lines_raw": sum(len(open(f).read().splitlines()) for f in fs)}
    return out


def main():
    if not os.path.exists(os.path.join(DATA, "access.jsonl")):
        sh([sys.executable, os.path.join(HERE, "gen.py"), DATA])
    res = {"machine": f"{platform.machine()} {platform.system()} {platform.mac_ver()[0]}", "date": time.strftime("%Y-%m-%d"),
           "runs": RUNS, "rustc": sh(["rustc", "--version"]).stdout.strip()}
    fr, ff, rb, rs = builds()
    ports = port_builds()
    if ports:
        res["langs"] = langs.versions()
    res["source"] = source()
    res["size"] = sizes(fr, ff, rb, ports)
    if "--skip-run" not in sys.argv:
        res["run"] = run_times(fr, ff, rb, ports)
    if "--skip-build-time" not in sys.argv:
        res["build"] = build_times(rs)
    old = os.path.join(HERE, "results.json")  # --skip-run / --skip-build-time keep the old rows of that part
    if os.path.exists(old):
        res = {**{k: v for k, v in json.load(open(old)).items() if k in ("run", "build")}, **res}
    json.dump(res, open(old, "w"), indent=1)
    print(json.dumps({k: v for k, v in res.items() if k not in ("run",)}, indent=1))
    if "run" in res:
        r = res["run"]
        print("\n| | time, s | peak memory, MB |\n|---|---:|---:|")
        for k in r["time_s"]:
            print(f"| {k} | {r['time_s'][k]:.3g} | {r['memory_mb'][k]:.0f} |")
        print("load", r["load"])


main()
