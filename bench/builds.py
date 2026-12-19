"""Lets a benchmark be built first, beside other work, and measured later alone on the machine (bench/final.sh).

The harnesses build with builds.run(command, ...), which is subprocess.run unless these are set:
  BENCH_BUILDS  a folder with what was built, for one commit
  BENCH_PHASE   build: commands run and are written down, with the SHA-256 of what they made when the harness ends;
                measure: a command whose output is still there, byte for byte, is not run again
  BENCH_STEP    a name of the step; the same in both phases
Only calls of compilers with a named output count (-o X and the like; of cargo the programs in --target-dir). The
temporary folders of a harness (tempfile.mkdtemp) are the same ones in both phases and are not deleted; the second
phase starts with only the built files in them. bench/public and the http server of bench/parallel keep all programs in
one folder: seal(folder) at the end of the first phase, sealed(folder) in the second. Harnesses that time a build must not be used with it: they call
subprocess themselves, and bench/final.sh does not set the variables for them.
"""
import atexit, functools, hashlib, json, os, shutil, subprocess, sys, tempfile

ROOT, PHASE = os.environ.get("BENCH_BUILDS"), os.environ.get("BENCH_PHASE")
COMPILERS = {"rustc": None, "clang": None, "clang++": None, "cc": None, "gcc": None, "g++": None, "c++": None, "nasm": None, "swiftc": None,
             "javac": None, "jar": None, "kotlinc": None, "go": "build", "zig": "build-exe", "dotnet": ("build", "publish"), "fledge": "build", "cargo": "build"}
made, old, inside = {}, {}, []  # this run's commands; the first phase's; commands that had to run in the second


def outputs(cmd):
    if os.path.basename(cmd[0]) == "cargo":
        return [os.path.abspath(os.path.join(cmd[cmd.index("--target-dir") + 1], "release"))] if "--target-dir" in cmd else []
    out = [cmd[i + 1] for i, a in enumerate(cmd[:-1]) if a in ("-o", "--file") or a == "-d" and os.path.basename(cmd[0]) in ("javac", "kotlinc")]
    return [os.path.abspath(p) for p in out + [a.split("=", 1)[1] for a in cmd if a.startswith("-femit-bin=")]]


def digest(path):
    """of a file, or of all files of a folder; "" when there is nothing"""
    h = hashlib.sha256()
    if os.path.isdir(path):
        for d, ds, fs in os.walk(path):
            ds.sort()
            for f in sorted(fs):
                p = os.path.join(d, f)
                h.update(f"{os.path.relpath(p, path)} {digest(p)}\n".encode())
        return h.hexdigest()
    if not os.path.isfile(path):
        return ""
    with open(path, "rb") as f:
        while b := f.read(1 << 20):
            h.update(b)
    return h.hexdigest()


tool = functools.lru_cache(None)(digest)


def counts(cmd):
    sub = COMPILERS.get(os.path.basename(cmd[0]), False)
    return sub is not False and (sub is None or len(cmd) > 1 and cmd[1] in ((sub,) if isinstance(sub, str) else sub)) and bool(outputs(cmd))


def key(cmd, cwd, env):
    """the command, where it runs, what it finds changed in the environment, and its input files"""
    out = set(outputs(cmd))
    files = {a: digest(os.path.join(cwd or ".", a)) for a in cmd[1:] if os.path.isfile(os.path.join(cwd or ".", a)) and os.path.abspath(a) not in out}
    diff = sorted((k, v) for k, v in (env or {}).items() if os.environ.get(k) != v)
    return hashlib.sha256(json.dumps([cmd, cwd or "", diff, files, tool(shutil.which(cmd[0]) or cmd[0])]).encode()).hexdigest()


def run(cmd, **kw):
    if not ROOT or not counts(cmd):
        return subprocess.run(cmd, **kw)
    k = key(cmd, kw.get("cwd"), kw.get("env"))
    if PHASE == "measure" and k in old:
        text = old[k]["stdout"]
        return subprocess.CompletedProcess(cmd, 0, text if kw.get("text") else text.encode(), "" if kw.get("text") else b"")
    r = subprocess.run(cmd, **kw)
    if PHASE == "measure":
        inside.append(" ".join(cmd))
    elif r.returncode == 0:
        so = r.stdout or ""
        made[k] = {"cmd": cmd, "stdout": so if isinstance(so, str) else so.decode(errors="replace"), "out": outputs(cmd)}
    return r


def programs(folder):
    """{file: SHA-256} of what was built in it, without the compilers' own work files"""
    skip = {"deps", "build", "incremental", "examples", ".fingerprint", "obj", "zig-cache", "zig-global", ".zig-cache", "node_modules"}
    out = {}
    for d, ds, fs in os.walk(folder):
        ds[:] = [x for x in ds if x not in skip]
        for f in fs:
            p = os.path.join(d, f)
            if f.endswith((".dll", ".jar", ".class", ".dylib", ".so")) or os.access(p, os.X_OK):
                out[os.path.relpath(p, folder)] = digest(p)
    return out


def page_of(folder):
    return os.path.join(ROOT, "folder-" + hashlib.sha256(os.path.abspath(folder).encode()).hexdigest()[:12] + ".json")


def seal(folder):
    if ROOT and PHASE == "build":
        with open(page_of(folder), "w", encoding="utf-8") as f:
            json.dump({"folder": os.path.abspath(folder), "files": programs(folder)}, f, indent=1)


@functools.lru_cache(None)
def sealed(folder):
    """True when measuring and every program in it is the one that was built; then nothing is to be built"""
    if not ROOT or PHASE != "measure" or not os.path.exists(page_of(folder)):
        return False
    with open(page_of(folder), encoding="utf-8") as f:
        want = json.load(f)["files"]
    now = programs(folder)
    bad = [p for p, h in want.items() if now.get(p) != h]
    print(f"builds: {folder}: {len(want)} files as they were built" if not bad else f"builds: {folder}: changed, so built again: {bad[:5]}", file=sys.stderr)
    return not bad


def start():
    global old
    name = "-".join([os.environ.get("BENCH_STEP", "x").replace(":", "-"), os.path.basename(os.path.dirname(os.path.abspath(sys.argv[0]))), os.path.basename(sys.argv[0])])
    page = os.path.join(ROOT, name + ".json")
    os.makedirs(ROOT, exist_ok=True)
    if PHASE == "measure" and not os.path.exists(page):
        return  # nothing was built for it
    if PHASE == "measure":
        with open(page, encoding="utf-8") as f:
            old = json.load(f)
        # what the harness deleted itself ("") was only a step on the way; everything else has to be the same file
        changed = [p for c in old.values() for p, h in c["hash"].items() if h and digest(p) != h]
        if changed:
            print(f"builds: changed since they were built, so all are built again: {changed}", file=sys.stderr)
            old = {}
    keep = {p for c in old.values() for p in c["out"]}
    top = f"fledge-{hashlib.sha256(page.encode()).hexdigest()[:12]}"
    mine, rmtree = [], shutil.rmtree

    def clean(d):
        """deletes all that was not built; True when something that was is left"""
        full = False
        for e in os.scandir(d):
            if e.path in keep or e.is_dir(follow_symlinks=False) and clean(e.path):
                full = True
            elif e.is_dir(follow_symlinks=False):
                rmtree(e.path, ignore_errors=True)
            else:
                os.unlink(e.path)
        return full

    def mkdtemp(suffix=None, prefix=None, dir=None):
        d = os.path.join(os.path.abspath(dir or tempfile.gettempdir()), f"{top}-{len(mine)}")
        mine.append(d)
        os.makedirs(d, exist_ok=True)
        clean(d)
        return d

    def remove(path, ignore_errors=False, *a, **kw):
        p = os.path.abspath(path)
        if p not in mine:
            rmtree(path, ignore_errors or any(p.startswith(m + os.sep) for m in mine), *a, **kw)

    tempfile.mkdtemp, shutil.rmtree = mkdtemp, remove

    def end():
        if PHASE == "measure":
            with open(os.path.join(ROOT, "inside.tsv"), "a", encoding="utf-8") as f:
                f.writelines(f"{os.environ.get('BENCH_STEP', '')}\t{c}\n" for c in inside)
            print(f"builds: {len(old)} taken as they were, {len(inside)} built during the measurement" + "".join("\n  " + c for c in inside), file=sys.stderr)
            return
        n = {}
        for c in made.values():
            if os.path.basename(c["cmd"][0]) == "cargo" and any(c["out"][0].startswith(m + os.sep) for m in mine):  # only the programs stay
                for x in ("deps", "build", "incremental", "examples", ".fingerprint"):
                    rmtree(os.path.join(c["out"][0], x), ignore_errors=True)
            for p in c["out"]:
                n[p] = n.get(p, 0) + 1
        rows = {k: {**c, "hash": {p: digest(p) for p in c["out"]}} for k, c in made.items() if all(n[p] == 1 for p in c["out"])}  # one path, one program
        with open(page, "w", encoding="utf-8") as f:
            json.dump(rows, f, indent=1)
        keep.update(p for c in rows.values() for p in c["out"])
        with open(os.path.join(ROOT, "folders"), "a", encoding="utf-8") as f:
            f.writelines(d + "\n" for d in mine)
        for d in mine:
            clean(d)

    atexit.register(end)


if ROOT:
    start()
