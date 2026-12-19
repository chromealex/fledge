#!/usr/bin/env python3
"""Helpers of bench/reproduce.sh: tool versions, machine info, merging new tables into copies of the READMEs, and
the variance of a few rows.

  reproduce.py versions [--allow-mismatch]      tools found against those the committed tables used; exit 3 if a
                                                compiler differs (or is missing) and --allow-mismatch is not given
  reproduce.py machine                          CPU, cores, RAM, OS, load, fledge version and commit, as Markdown
  reproduce.py langs-missing                    the columns of bench/langs.py whose tools are not installed
  reproduce.py merge TREE TABLE.md...           puts the numbers of generated tables into TREE/bench/README.md,
                                                TREE/bench/*/README.md and TREE/bench/*/*/README.md where a table
                                                has the same chart (renamed rows and columns of bench/README.md are
                                                mapped); prints what it changed
  reproduce.py variance OUT.md [--sessions 3] [--runs 10]   times a few rows again and again, writes the spread
"""
import glob, os, platform, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")

# What the committed tables used (bench/README.md, bench/modules/README.md, 18 December 2026). Compilers decide the
# compiled tables, so a different one stops the run; interpreters only fill their own columns, so they warn.
COMPILERS = {
    "rustc": (["rustc", "--version"], r"rustc (\S+)", "1.99.1"),
    "clang": (["clang", "--version"], r"clang version (\S+)", "17.0.0"),
}
INTERPRETERS = {
    "python": ([sys.executable, "--version"], r"Python (\S+)", "3.15.2"),
    "node": (["node", "--version"], r"v(\S+)", "22.23"),
    "bun": (["bun", "--version"], r"(\S+)", "1.4.5"),
    "php": (["php", "--version"], r"PHP (\S+)", "8.6.1"),
    "ruby": (["ruby", "--version"], r"ruby (\S+)", "4.0.10"),
    "lua": (["lua", "-v"], r"Lua (\S+)", "5.5.1"),
    "luajit": (["luajit", "-v"], r"LuaJIT (\d+\.\d+)", "2.1"),
}
if os.path.exists(os.path.join(ROOT, "bench", "final.json")):  # after bench/final.sh: the versions it found
    with open(os.path.join(ROOT, "bench", "final.json"), encoding="utf-8") as f:
        USED = {r[0]: r[1] for r in json.load(f)["versions"]}
    for tools in COMPILERS, INTERPRETERS:
        tools.update({k: (c, p, USED.get(k, v)) for k, (c, p, v) in tools.items()})


def sh(cmd):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        return (r.stdout + r.stderr).strip()
    except (OSError, subprocess.TimeoutExpired):
        return ""


def version(cmd, pattern):
    m = re.search(pattern, sh(cmd)) if shutil.which(cmd[0]) else None
    return m.group(1) if m else None


def same(found, want):
    """want is a prefix of found, by components: 22.23 matches 22.23.5"""
    return found is not None and found.split(".")[: len(want.split("."))] == want.split(".")


def versions(allow):
    bad = []
    print("| tool | found | tables used | |\n|---|---|---|---|")
    for kind, tools in (("compiler", COMPILERS), ("interpreter", INTERPRETERS)):
        for name, (cmd, pat, want) in tools.items():
            found = version(cmd, pat)
            ok = same(found, want)
            note = "same" if ok else ("MISSING" if found is None else "DIFFERENT")
            if not ok and kind == "compiler":
                bad.append(name)
            print(f"| {name} | {found or '–'} | {want} | {note}{'' if ok or kind == 'compiler' else ' (warning: its columns differ or stay empty)'} |")
    if bad and not allow:
        print(f"\nreproduce: {', '.join(bad)} differ from the versions of the committed tables; install those, or pass "
              "--allow-mismatch to measure anyway (say so next to the numbers)", file=sys.stderr)
        return 3
    return 0


def machine():
    sysname = platform.system()
    cpu, cores, ram, osname = platform.processor() or platform.machine(), str(os.cpu_count()), "?", f"{sysname} {platform.release()}"
    if sysname == "Darwin":
        cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"]) or cpu
        p, e = sh(["sysctl", "-n", "hw.perflevel0.physicalcpu"]), sh(["sysctl", "-n", "hw.perflevel1.physicalcpu"])
        cores += f" ({p} performance, {e} efficiency)" if p and e else ""
        ram = f"{int(sh(['sysctl', '-n', 'hw.memsize']) or 0) / 2**30:.0f} GB"
        osname = f"macOS {sh(['sw_vers', '-productVersion'])} (Darwin {platform.release()})"
        power = sh(["pmset", "-g", "batt"]).split("\n")[0].replace("Now drawing from ", "").strip("'")
    else:
        try:
            cpu = next(l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith(("model name", "Model")))
        except (OSError, StopIteration):
            pass
        try:
            kb = next(int(l.split()[1]) for l in open("/proc/meminfo") if l.startswith("MemTotal"))
            ram = f"{kb / 2**20:.0f} GB"
        except (OSError, StopIteration):
            pass
        try:
            osname = next(l.split("=", 1)[1].strip().strip('"') for l in open("/etc/os-release") if l.startswith("PRETTY_NAME")) + f" (Linux {platform.release()})"
        except (OSError, StopIteration):
            pass
        power = ""
    load = " ".join(f"{x:.1f}" for x in os.getloadavg())
    commit = sh(["git", "-C", ROOT, "rev-parse", "--short=10", "HEAD"])
    dirty = " (with local changes)" if sh(["git", "-C", ROOT, "status", "--porcelain", "--untracked-files=no"]) else ""
    rows = [("date", time.strftime("%Y-%m-%d %H:%M %Z")), ("CPU", cpu), ("cores", cores), ("RAM", ram), ("OS", osname),
            ("load (1, 5, 15 min) at start", load), ("power", power), ("fledge", (sh([FLEDGE, "--version"]) or "not built").split("\n")[0]),
            ("commit", commit + dirty)]
    print("| | |\n|---|---|")
    for k, v in rows:
        if v:
            print(f"| {k} | {v} |")


# ---------------------------------------------------------------- merging tables
CHART = re.compile(r"<!-- chart: ([\w-]+)")
IMAGE = re.compile(r"^!\[.*\]\((?:\.\./)*(?:bench/)?charts/([\w-]+)\.svg\)")
# bench/README.md shows bench/run.py's tables under other chart, row and column names
README_CHART = {"run-time": "run-time-m3", "memory": "memory-m3", "size": "size-m3", "compile-time": "build-time-m3",
                "langs-run-time": "langs-run-time-m3", "langs-memory": "langs-memory-m3", "langs-size": "langs-size-m3",
                "langs-build-time": "langs-build-time-m3"}
COLUMN = {"fledge": ["fledge", "fledge fast"], "fledge --release": ["fledge release"],
          "fledge --release, 1 thread": ["fledge release, 1 thread"]}
ROW = {"matmul": "matrix multiply", "nbody": "n-body"}


def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


def plain(c):
    return c.replace("🟢", "").replace("🔴", "").replace("**", "").strip()


def tables(lines):
    """[(chart name, header line index, columns, {row name: line index})]; the chart is the nearest
    `<!-- chart: NAME` or `![..](bench/charts/NAME.svg)` line above the header, blank lines skipped"""
    out, i = [], 0
    while i < len(lines):
        if lines[i].startswith("|") and i + 1 < len(lines) and re.match(r"^\|\s*-", lines[i + 1]):
            chart, j = None, i - 1
            while j >= 0 and i - j <= 4 and not lines[j].startswith("|"):
                m = CHART.search(lines[j]) or IMAGE.match(lines[j])
                if m:
                    chart = m.group(1)
                    break
                j -= 1
            cols = cells(lines[i])[1:]
            rows, k = {}, i + 2
            while k < len(lines) and lines[k].startswith("|"):
                rows[plain(cells(lines[k])[0])] = k
                k += 1
            out.append((chart, i, cols, rows))
            i = k
        else:
            i += 1
    return out


def norm(s):
    return re.sub(r"[^a-z0-9+]", "", s.lower())


def find_col(col, cols):
    for c in [col] + COLUMN.get(col, []):
        for i, x in enumerate(cols):
            if norm(x) == norm(c):
                return i
    return None


def find_row(row, rows):
    if row in rows:
        return rows[row]
    keys = [norm(row), norm(ROW.get(row, row))]
    for name, at in rows.items():
        n = norm(name)
        if any(n == k for k in keys):
            return at
    for name, at in rows.items():  # fib -> fib(42), sieve -> sieve, 50M
        if any(norm(name.split("(")[0].split(",")[0]) == k for k in keys):
            return at
    return None


def merge(tree, files):
    gen = {}
    for f in files:
        lines = open(f, encoding="utf-8").read().split("\n")
        for chart, h, cols, rows in tables(lines):
            if chart:
                gen[chart] = (cols, {r: cells(lines[at])[1:] for r, at in rows.items()})
    caption = machine_caption()
    main = os.path.join(tree, "bench", "README.md")
    docs = [main] + sorted(
        glob.glob(os.path.join(tree, "bench", "*", "README.md")) + glob.glob(os.path.join(tree, "bench", "*", "*", "README.md")))
    used = set()
    for doc in docs:
        lines = open(doc, encoding="utf-8").read().split("\n")
        changed = 0
        for chart, h, cols, rows in tables(lines):
            if not chart:
                continue
            src = next((g for g in gen if g == chart or (doc == main and README_CHART.get(g) == chart)), None)
            if not src:
                continue
            used.add(src)
            gcols, grows = gen[src]
            n = 0
            for r, vals in grows.items():
                at = find_row(r, rows)
                if at is None:
                    print(f"  {os.path.relpath(doc, tree)} {chart}: no row for {r!r}, left out", file=sys.stderr)
                    continue
                row = cells(lines[at])
                for gc, v in zip(gcols, vals):
                    ci = find_col(gc, cols)
                    if ci is not None and plain(v) not in ("", "–"):
                        row[ci + 1] = plain(v)
                        n += 1
                lines[at] = "| " + " | ".join(row) + " |"
            # the caption of the chart says where the new numbers come from
            for j in range(h - 1, max(h - 5, -1), -1):
                if CHART.search(lines[j]):
                    lines[j] = re.sub(r'caption="[^"]*"', f'caption="{caption}"', lines[j])
                    break
            print(f"  {os.path.relpath(doc, tree)}: {chart} <- {src}, {n} cells")
            changed += n
        if changed:
            open(doc, "w", encoding="utf-8").write("\n".join(lines))
    for g in sorted(set(gen) - used):
        print(f"  {g}: no table with this chart in the READMEs; see the tables folder")


def machine_caption():
    if platform.system() == "Darwin":
        cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"]).replace("Apple ", "")
        osname = "macOS " + sh(["sw_vers", "-productVersion"])
    else:
        cpu, osname = platform.machine(), f"{platform.system()} {platform.release()}"
    return f"{cpu}, {osname}, {time.strftime('%Y-%m-%d')}, load {os.getloadavg()[0]:.0f}, bench/reproduce.sh"


# ---------------------------------------------------------------- variance
VARIANCE_ROWS = ["fib", "matmul", "words", "trees"]


def variance(out, sessions, runs):
    """Builds a few programs of bench/ in Fledge release, C (clang -O3) and Rust; runs them `runs` times per session,
    interleaved, `sessions` times; writes the spread within a session and between the medians of the sessions."""
    tmp = tempfile.mkdtemp(dir=os.path.join(ROOT, "target"))
    exe = {}
    for b in VARIANCE_ROWS:
        src = os.path.join(HERE, b, b)
        for lang, cmd in (("Fledge release", [FLEDGE, "build", "--release", src + ".fdg", "-o"]),
                          ("C", ["clang", "-O3", src + ".c", "-lm", "-o"]),
                          ("Rust", ["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", src + ".rs", "-o"])):
            x = os.path.join(tmp, f"{b}-{lang.split()[0].lower()}")
            subprocess.run(cmd + [x], check=True, capture_output=True)
            exe[(b, lang)] = x
    times = {k: [] for k in exe}
    for s in range(sessions):
        for _ in range(runs):
            for k, x in exe.items():
                t = time.perf_counter()
                subprocess.run([x], check=True, capture_output=True)
                times[k].append((s, time.perf_counter() - t))
        print(f"session {s + 1} of {sessions} done, load {os.getloadavg()[0]:.1f}", file=sys.stderr, flush=True)
    shutil.rmtree(tmp, ignore_errors=True)
    lines = [f"{sessions} sessions of {runs} interleaved runs each, {time.strftime('%Y-%m-%d')}, "
             f"load {os.getloadavg()[0]:.1f} at the end. Seconds.", "",
             "| row | median | min | max | quartile spread | max-min | between sessions |",
             "|---|---:|---:|---:|---:|---:|---:|"]
    worst = []
    for (b, lang), ts in times.items():
        v = [t for _, t in ts]
        med = statistics.median(v)
        q = statistics.quantiles(v, n=4)
        meds = [statistics.median([t for s, t in ts if s == i]) for i in range(sessions)]
        iqr, rng, ses = (q[2] - q[0]) / med, (max(v) - min(v)) / med, (max(meds) - min(meds)) / med
        worst.append(max(iqr, ses))
        lines.append(f"| {b}, {lang} | {med:.3g} | {min(v):.3g} | {max(v):.3g} | {iqr:.1%} | {rng:.1%} | {ses:.1%} |")
    lines += ["", f"Largest quartile or session spread: {max(worst):.1%}; median over the rows: {statistics.median(worst):.1%}."]
    text = "\n".join(lines) + "\n"
    open(out, "w").write(text)
    print(text)


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == "versions":
        sys.exit(versions("--allow-mismatch" in a))
    if a[0] == "machine":
        machine()
    elif a[0] == "langs-missing":
        sys.path.insert(0, HERE)
        import langs
        print(", ".join(c for c in langs.COLS if c not in langs.available()))
    elif a[0] == "merge":
        merge(a[1], a[2:])
    elif a[0] == "variance":
        opt = lambda n, d: int(a[a.index(n) + 1]) if n in a else d
        variance(a[1], opt("--sessions", 3), opt("--runs", 10))
    else:
        sys.exit(__doc__)
