"""Shared runner for module benchmarks that run whole programs (bench/modules/jobs, websocket): run time, peak
memory, binary size and source size, in the two kinds of tables of RULES.md (compiled, interpreters)."""
import os, re, shutil, statistics, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import marks  # noqa: E402

IS_MAC = sys.platform == "darwin"
INTERPRETERS = ["fledge run", "fledge interp", "python", "node", "bun", "php", "ruby", "lua", "luajit"]

def sh(c, **k):
    r = subprocess.run(c, capture_output=True, text=True, **k)
    if r.returncode:
        sys.exit(f"failed: {' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout

def measure(cmd, want, runs):
    """median time and the peak memory (MB) of the median run"""
    res = []
    for _ in range(runs):
        t = time.perf_counter()
        r = subprocess.run(["/usr/bin/time", "-l" if IS_MAC else "-v", *cmd], capture_output=True, text=True)
        dt = time.perf_counter() - t
        if r.returncode or r.stdout.strip() != want:
            sys.exit(f"wrong result of {cmd}: {r.stdout[-200:]!r} {r.stderr[-300:]}")
        m = re.search(r"(\d+)\s+maximum resident set size", r.stderr) or re.search(r"Maximum resident set size \(kbytes\): (\d+)", r.stderr)
        res.append((dt, int(m.group(1)) / (1048576 if IS_MAC else 1024)))
    res.sort()
    return res[len(res) // 2]

def source(path):
    t = open(path).read()
    t = re.sub(r"/\*.*?\*/", "", t, flags=re.S)
    t = re.sub(r'""".*?"""', "", t, flags=re.S)
    mark = "#" if path.endswith((".py", ".rb")) else "//"
    code = [l for l in t.splitlines() if l.strip() and not l.strip().startswith(mark) and l.strip() != "<?php"]
    r = subprocess.run(["node", "-e", "const {encode}=require('gpt-tokenizer/encoding/o200k_base');"
                        "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(encode(s).length))"],
                       input="\n".join(code), capture_output=True, text=True, cwd=os.path.join(ROOT, "bench"))
    return f"{len(code)} / {r.stdout.strip()}" if r.returncode == 0 and r.stdout.strip().isdigit() else str(len(code))

def fledge_builds(src, tmp):
    out = {}
    for mode, flags in (("fledge --release", ["--release"]), ("fledge", [])):
        b = os.path.join(tmp, os.path.basename(src) + str(len(flags)))
        sh([FLEDGE, "build", *flags, src, "-o", b])
        out[mode] = b
    return out

def table(chart, cols, rows, higher=False):
    out = [chart, ""]
    if higher:
        out.append("<!-- higher is better -->")
    out += ["| | " + " | ".join(cols) + " |", "|---|" + "---:|" * len(cols)]
    for label, cells in rows:
        out.append("| " + label + " | " + " | ".join(marks.mark_row(cells, higher)) + " |")
    return "\n".join(out) + "\n"

def report(module, workloads, compiled, interp, runs, notes=""):
    """workloads: [(label, args, expected output)]; compiled/interp: column -> (command, source, binary) or None.
    Prints the markdown section of bench/modules/README.md."""
    load = os.getloadavg()[0]
    date = time.strftime("%Y-%m-%d")
    cap = f"Apple M3 Ultra, {date}, load {load:.0f}"
    print(f"Apple M3 Ultra, macOS 15.6, {date}, load about {load:.0f} (other agents); median of {runs} runs. {notes}\n")
    for kind, cols in (("compiled", compiled), ("interpreters", interp)):
        res = {}
        for c, spec in cols.items():
            for label, args, want in workloads:
                res[(c, label)] = measure(spec[0] + args, want, runs) if spec else None
                if spec:
                    print(f"  {kind} {c} {label}: {res[(c, label)][0]:.3f} s", file=sys.stderr)
        names = list(cols)
        cell = lambda r, f: "n/a" if r is None else f(r)
        print(f"### {kind.capitalize()}: run time, seconds\n")
        print(table(f'<!-- chart: {module}-{kind}-time unit=" s" title="{module} ({kind}): run time" caption="{cap}" -->', names,
                    [(l, [cell(res[(c, l)], lambda r: f"{r[0]:.3f}") for c in names]) for l, _, _ in workloads]))
        print(f"### {kind.capitalize()}: peak memory, MB\n")
        print(table(f'<!-- chart: {module}-{kind}-memory unit=" MB" title="{module} ({kind}): peak memory" caption="{cap}" -->', names,
                    [(l, [cell(res[(c, l)], lambda r: f"{r[1]:.1f}") for c in names]) for l, _, _ in workloads]))
        rows = [("source: lines / tokens", [source(cols[c][1]) if cols[c] else "n/a" for c in names])]
        if kind == "compiled":
            rows.insert(0, ("binary, KB", [f"{os.path.getsize(cols[c][2]) // 1024}" if cols[c] and cols[c][2] else "n/a" for c in names]))
        print(f"### {kind.capitalize()}: size\n")
        print(table(f'<!-- chart: {module}-{kind}-size unit="" title="{module} ({kind}): size" caption="{cap}" -->', names, rows))
