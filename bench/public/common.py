"""Shared harness of the public suites in bench/public (plb2, kostya, hanabi, awfy): build every language's program,
check that all print the same, measure best of N, write README tables with bench/marks.py and bench/charts.py.

A suite module defines TASKS = {task: {"full": [args], "small": [args], "interp": [args]}} and COLUMNS =
{column: Column}. Column.build(task) gives the commands that build that language's program (or []), Column.cmd(task)
the command that runs it (arguments are appended), Column.has(task) whether the language has the task.
The first column of REFERENCE gives the output the others must match.
Set BENCH_PUBLIC_SAMPLES to a new file to log each attempted measurement as JSON Lines.
The log includes failed runs and wrong answers. Times are in seconds and peak RSS is in KiB.
"""
import hashlib, json, os, platform, shutil, subprocess, sys, time
from contextlib import nullcontext

PUBLIC = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(PUBLIC, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
BREW = "/opt/homebrew/opt"
sys.path.insert(0, os.path.join(ROOT, "bench"))
import builds  # noqa: E402
import native  # noqa: E402
from marks import mark_row  # noqa: E402


class Column:
    def __init__(self, cmd, build=None, has=None, kind="compiled"):
        self.cmd, self._build, self._has, self.kind = cmd, build, has, kind

    def build(self, task):
        return self._build(task) if self._build else []

    def has(self, task):
        return self._has(task) if self._has else True


def fledge_columns(fdg_dir, out):
    """the four Fledge columns: release (--native, as the other compilers use this processor), fast, interp, run"""
    src = lambda t: os.path.join(fdg_dir, t + ".fdg")
    exe = lambda t, m: os.path.join(out, f"{t}.fledge-{m}")
    has = lambda t: os.path.exists(src(t))
    return {
        "Fledge release": Column(lambda t: [exe(t, "release")], lambda t: [[FLEDGE, "build", "--release", "--native", src(t), "-o", exe(t, "release")]], has),
        "Fledge fast": Column(lambda t: [exe(t, "fast")], lambda t: [[FLEDGE, "build", src(t), "-o", exe(t, "fast")]], has),
        "Fledge interp": Column(lambda t: [FLEDGE, "run", "--interpret", src(t)], None, has, "interp"),
        "Fledge run": Column(lambda t: [FLEDGE, "run", src(t)], None, has, "interp"),
    }


def sh(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, **kw)


def run(cmd, args, stdin=None, timeout=1800):
    with open(stdin, "rb") if stdin else open(os.devnull, "rb") as f:
        try:
            r = subprocess.run(cmd + [str(a) for a in args], stdin=f, capture_output=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return None, b"timeout"
    return (r.stdout if r.returncode == 0 else None), r.stderr


def digest(b):
    return hashlib.md5(b).hexdigest() if b is not None else None


def prepare(suite, tasks=None, compiled_only=False):
    os.makedirs(suite.OUT, exist_ok=True)
    usable = {}
    for t in tasks or suite.TASKS:
        for col, c in suite.COLUMNS.items():
            if (compiled_only and c.kind == "interp") or not c.has(t):
                continue
            ok = True
            for b in [] if builds.sealed(suite.OUT) else c.build(t):
                r = sh(b, timeout=1800)
                if r.returncode:
                    print(f"build failed: {t} {col}: {r.stderr.decode(errors='replace')[-400:]}")
                    ok = False
                    break
            if ok:
                usable.setdefault(t, {})[col] = c.cmd(t)
    return usable


def verify(suite, sizes=("small", "full", "interp")):
    """every column against the reference column (the suite's `normalize(task, output)` if it has one)"""
    cmds = prepare(suite)
    ok = True
    for t, cols in cmds.items():
        for size in sizes:
            args = suite.TASKS[t][size]
            stdin = suite.TASKS[t].get("stdin")
            ref_col = next(c for c in suite.REFERENCE if c in cols)
            want, err = run(cols[ref_col], args, stdin)
            if want is None:
                print(f"FAIL {t} {ref_col} {size}: {err.decode(errors='replace')[-300:]}")
                ok = False
                continue
            for col, cmd in cols.items():
                if col == ref_col or (size == "full" and suite.COLUMNS[col].kind == "interp") or \
                        (size == "interp" and suite.COLUMNS[col].kind != "interp"):
                    continue
                got, err = run(cmd, args, stdin)
                norm = getattr(suite, "normalize", lambda t, b: b)
                if got is None or norm(t, got) != norm(t, want):
                    ok = False
                    print(f"FAIL {t} {col} {size}: " + ("output differs" if got is not None else err.decode(errors="replace")[-300:]))
                else:
                    print(f"ok {t} {col} {size}", flush=True)
    print("all outputs agree" if ok else "SOME OUTPUTS DIFFER")
    return ok


LAUNCH_C = r"""
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include "clock.h"
#include <unistd.h>
int main(int argc, char **argv) {
    struct timespec a, b;
    struct rusage r;
    int status;
    clock_gettime(STEADY, &a);
    pid_t p = fork();
    if (p == 0) { execvp(argv[2], argv + 2); _exit(127); }
    if (p < 0 || wait4(p, &status, 0, &r) != p) return 1;
    clock_gettime(STEADY, &b);
    FILE *f = fopen(argv[1], "w");
    if (!f) return 1;
#ifdef __APPLE__
    r.ru_maxrss /= 1024;
#endif
    long long cpu_us = (r.ru_utime.tv_sec + r.ru_stime.tv_sec) * 1000000LL
                     + r.ru_utime.tv_usec + r.ru_stime.tv_usec;
    fprintf(f, "%.6f %ld %lld\n", (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) * 1e-9, r.ru_maxrss, cpu_us);
    if (ferror(f) || fclose(f)) return 1;
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}
"""


def timed(out, cmd, args, stdin):
    """(wall seconds, KiB, output, process CPU microseconds) of one run, or None if it failed"""
    native.check_all(cmd)
    launch = os.path.join(out, "launch")
    source = launch + ".c"
    current = False
    if os.path.isfile(source):
        with open(source) as f:
            current = f.read() == LAUNCH_C
    if not current:
        with open(source, "w") as f:
            f.write(LAUNCH_C)
    if not current or not os.path.exists(launch) or os.stat(source).st_mtime_ns > os.stat(launch).st_mtime_ns:
        subprocess.run(["cc", "-O2", "-I", os.path.join(ROOT, "bench"), launch + ".c", "-o", launch], check=True)
    with open(stdin, "rb") if stdin else open(os.devnull, "rb") as f:
        with open(launch + ".stdout", "wb") as o:
            r = subprocess.run([launch, launch + ".out", *cmd, *[str(a) for a in args]], stdin=f,
                               stdout=o, stderr=subprocess.PIPE)
    if r.returncode:
        return None
    with open(launch + ".out") as f:
        t, kb, cpu = f.read().split()
    with open(launch + ".stdout", "rb") as f:
        return float(t), int(kb), f.read(), int(cpu)


SLOW = 30.0  # seconds: slower runs are not repeated
LONG = 3.0  # slower ones are repeated twice


def schedule(columns, runs, interleave):
    """Keep the original column order by default. In paired rounds reverse
    the order, then rotate the next pair so another program starts."""
    names = list(columns)
    if not interleave:
        for col in names:
            for i in range(runs):
                yield col, i
    elif names:
        for i in range(runs):
            start = (i // 2) % len(names)
            order = names[start:] + names[:start]
            for col in reversed(order) if i % 2 else order:
                yield col, i


def measure(suite, runs=5, tasks=None, compiled_only=False, samples=None, interleave=False):
    cmds = prepare(suite, tasks, compiled_only)
    path = os.path.join(suite.HERE, "results.json")
    res = json.load(open(path)) if os.path.exists(path) else {}
    for t in tasks or list(suite.TASKS):
        if t not in cmds:
            continue
        r = {"date": time.strftime("%Y-%m-%d %H:%M"), "load_before": round(os.getloadavg()[0], 1), "compiled": {}, "interp": {},
             "native": True, "under_load": bool(os.environ.get("UNDER_LOAD"))}
        # Store the input used for this run even if a later release changes the defaults.
        for mode, attr in (("compiled", "LABEL_FULL"), ("interp", "LABEL_INTERP")):
            if (mode == "compiled" or not compiled_only) and hasattr(suite, attr):
                r[mode + "_label"] = getattr(suite, attr)(t)
        # a run counts only if its output is right: the same as the reference program's at that size
        norm = getattr(suite, "normalize", lambda t, b: b)
        ref = cmds[t][next(c for c in suite.REFERENCE if c in cmds[t])]
        want = {}
        for size in ("full", "interp"):
            got, err = run(ref, suite.TASKS[t][size], suite.TASKS[t].get("stdin"))
            if got is None:
                sys.exit(f"{t}: the reference program failed at {size}: {err[-300:]}")
            want[size] = norm(t, got)
        active, best = {}, {}
        if interleave:
            r["interleaved"] = True
        for col, cmd in cmds[t].items():
            kind = suite.COLUMNS[col].kind
            key, size = ("interp", "interp") if kind == "interp" else ("compiled", "full")
            old = res.get(t, {}).get(key, {}).get(col)
            if old and (t, col) in getattr(suite, "KEEP", ()):
                r[key][col] = old
            else:
                active[col] = (key, size, cmd)
        for col, i in schedule(active, runs, interleave):
            if col not in active:
                continue
            key, size, cmd = active[col]
            x = timed(suite.OUT, cmd, suite.TASKS[t][size], suite.TASKS[t].get("stdin"))
            status = "failed" if x is None else "ok" if norm(t, x[2]) == want[size] else "wrong output"
            if samples is not None:
                row = dict(suite=suite.NAME, task=t, column=col, size=size, repeat=i + 1, status=status,
                           s=x[0] if x else None, rss_kib=x[1] if x else None,
                           cpu_us=x[3] if x else None, load=round(os.getloadavg()[0], 1))
                print(json.dumps(row), file=samples, flush=True)
            if status != "ok":
                print(f"DROPPED {t} {col}: {status}", flush=True)
                del active[col]
                r[key].pop(col, None)
                continue
            secs, kb = best.get(col, x[:2])
            best[col] = min(secs, x[0]), min(kb, x[1])
            n = i + 1
            r[key][col] = {"s": round(best[col][0], 4), "mb": best[col][1] / 1024, "runs": n}
            if n == runs or best[col][0] > SLOW or best[col][0] > LONG and n >= 3:
                del active[col]
                print(t, col, best[col], n, flush=True)
        r["load_after"] = round(os.getloadavg()[0], 1)
        # A missing tool or a wrong answer must not remove a previous rival from the charts.
        for key in (("compiled",) if compiled_only else ("compiled", "interp")):
            missing = set(res.get(t, {}).get(key, {})) - set(r[key])
            if missing or (key == "compiled" and not r[key]):
                sys.exit(f"{t}: incomplete comparison, keeping the previous row. Missing {key}: {sorted(missing)}")
        if compiled_only and res.get(t, {}).get("interp"):
            meta = {k: v for k, v in r.items() if k not in ("compiled", "interp")}
            r = dict(res[t], compiled=r["compiled"], compiled_run=meta)
        res[t] = r
        json.dump(res, open(path, "w"), indent=1)


def verdict(fledge, others, tol=0.03):
    if fledge is None or not others:
        return None
    best = min(others)
    if abs(fledge - best) <= tol * max(fledge, best):
        return "tie"
    return "win" if fledge < best else "loss"


def table(rows, cols, what):
    have = [c for c in cols if any(c in v for _, v in rows)]
    out = ["| | " + " | ".join(have) + " |", "|---|" + "---:|" * len(have)]
    # The release check reads these cells. Keep RSS exact through the conversion from KiB.
    spec = ".15g" if what == "mb" else ".3g"
    for name, v in rows:
        cells = [format(v[c][what], spec) if c in v else "–" for c in have]
        out.append(f"| {name} | " + " | ".join(mark_row(cells)) + " |")
    return "\n".join(out)


ROSETTA = ("**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates "
           "with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.\n\n")


def measurement_note(records):
    notes = []
    if any(r.get("under_load") for _, r in records):
        notes.append("**Measured under load.** Other jobs ran on this machine. See the last table for load averages. Repeat on an idle machine.")
    if any(r["date"].startswith("2026-12-18") for _, r in records):
        notes.append("Runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).")
    return " ".join(notes) + "\n\n" if notes else ""


def tables(suite, title):
    """writes the part of README.md between <!-- results --> and <!-- /results -->; returns the summary"""
    res = json.load(open(os.path.join(suite.HERE, "results.json")))
    order = [t for t in suite.TASKS if t in res]
    # A fresh comparison of compilers must not redate the interpreter runs.
    records = [(t, res[t]) for t in order]
    if any("compiled_run" in r for _, r in records):
        records = [(t + " " + mode, res[t].get(mode + "_run", res[t]))
                   for t in order for mode in ("compiled", "interp") if res[t][mode]]
    compiled = [c for c, x in suite.COLUMNS.items() if x.kind != "interp"]
    interp = [c for c, x in suite.COLUMNS.items() if x.kind == "interp"]
    if getattr(suite, "COLLAPSE", False):
        # columns "Lang #file", one per program of the suite: each language keeps its fastest program
        compiled = list(dict.fromkeys(c.split(" #")[0] for c in compiled))
        interp = list(dict.fromkeys(c.split(" #")[0] for c in interp))
        for t in order:
            for key in ("compiled", "interp"):
                merged = {}
                for c, v in res[t][key].items():
                    lang = c.split(" #")[0]
                    if lang not in merged or v["s"] < merged[lang]["s"]:
                        merged[lang] = dict(v, program=c.split(" #")[1] if " #" in c else None)
                res[t][key] = merged
    # Do not combine translated Ruby results with native measurements.
    if any(row.get("native") and "Ruby" in row["interp"] for row in res.values()):
        for row in res.values():
            if not row.get("native"):
                row["interp"].pop("Ruby", None)
    parts, summary = [], {}
    for key, cols, label, fl in (("compiled", compiled, suite.LABEL_FULL, "Fledge release"),
                                 ("interp", interp, suite.LABEL_INTERP, "Fledge interp")):
        rows = [(res[t].get(key + "_run", res[t]).get(key + "_label", label(t)), res[t][key])
                for t in order if res[t][key]]
        if not rows:
            continue
        info = [res[t].get(key + "_run", res[t]) for t in order if res[t][key]]
        loads = [r[k] for r in info for k in ("load_before", "load_after")]
        dates = sorted(r["date"][:10] for r in info)
        span = dates[0] if dates[0] == dates[-1] else f"{dates[0]} to {dates[-1]}"
        machine = f"M3 Ultra, macOS {platform.mac_ver()[0]}, {span}, load {min(loads):.0f}-{max(loads):.0f}"
        runs = [v["runs"] for _, row in rows for v in row.values()]
        count = str(min(runs)) if min(runs) == max(runs) else f"{min(runs)}–{max(runs)}"
        cap = f"{machine}, best of {count}" + (", measured under load" if any(r.get("under_load") for r in info) else "")
        for what, unit, name in (("s", " s", "run time, seconds"), ("mb", " MB", "peak memory, MB")):
            chart = f"public-{suite.NAME}-{key}-{'time' if what == 's' else 'memory'}"
            kind = "compiled" if key == "compiled" else "interpreters"
            # results from before native.py stopped such programs
            warn = ROSETTA if any("Ruby" in v and not res[t].get("native") for t in order for v in [res[t][key]]) else ""
            parts.append(f"### {kind}: {name}\n\n{warn}<!-- chart: {chart} unit=\"{unit}\" title=\"{title}, {kind}: {name}\" caption=\"{cap}\" -->\n\n" + table(rows, cols, what) + "\n")
            counts = {"win": [], "tie": [], "loss": []}
            for t in order:
                v = res[t][key]
                rest = [c for c in cols if c in v and not c.startswith("Fledge")]
                r = verdict(v.get(fl, {}).get(what), [v[c][what] for c in rest])
                if r:
                    best = min(rest, key=lambda c: v[c][what])
                    counts[r].append(f"{t} ({v[fl][what]:.3g} vs {best} {v[best][what]:.3g})")
            summary[f"{key} {what}"] = counts
    json.dump(summary, open(os.path.join(suite.HERE, "summary.json"), "w"), indent=1)
    loads_txt = "\n".join(f"| {t} | {r['date']} | {r['load_before']} | {r['load_after']} |" for t, r in records)
    note = measurement_note(records)
    text = note + "\n".join(parts) + "\n### System load during the runs\n\n| task | started | load before | load after |\n|---|---|---:|---:|\n" + loads_txt + "\n"
    readme = os.path.join(suite.HERE, "README.md")
    r = open(readme).read()
    a, b = r.index("<!-- results -->") + len("<!-- results -->"), r.index("<!-- /results -->")
    open(readme, "w").write(r[:a] + "\n\n" + text + "\n" + r[b:])
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "marks.py"), readme], check=True)
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "charts.py"), readme], check=True)
    for k, v in summary.items():
        print(k, {x: len(y) for x, y in v.items()}, "losses:", "; ".join(v["loss"]))
    return summary


def main(suite, title):
    a = sys.argv[1:]
    if a and a[0] == "verify":
        sys.exit(0 if verify(suite, ("small",) if "--small" in a else ("small", "full", "interp")) else 1)
    elif a and a[0] == "build":
        prepare(suite)
        builds.seal(suite.OUT)
    elif a and a[0] == "measure":
        tasks = [x for x in a[1:] if x in suite.TASKS]
        runs = int(next((x for x in a[1:] if x.isdigit()), 5))
        log = os.environ.get("BENCH_PUBLIC_SAMPLES")
        with open(log, "x", encoding="utf-8") if log else nullcontext() as samples:
            measure(suite, runs, tasks, "--compiled-only" in a, samples, "--interleave" in a)
    elif a and a[0] == "tables":
        tables(suite, title)
    else:
        print(suite.__doc__)
