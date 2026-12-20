#!/usr/bin/env python3
"""The data-dependent modules on inputs that nobody tuned for: bench.py GROUP [runs] [--min] [--only=TEXT] [--md=FILE]

GROUP is gz-pack, gz-unpack, png-read, png-write, png-level, jpeg-read, jpeg-write, json, csv, regex, or size (how small
gzip, PNG and JPEG get and whether they come back right; no times). png-level puts size and write time of opaque
pictures side by side, for Pillow and PHP at their default level and at the one whose time is nearest Fledge's. Every input is timed twice: `large` files as often in
one process as makes about 20 MB of work (pictures: 6 million pixels), `small` ones once in a fresh process, which
includes its start. All languages read the same files and must print the same, except sizes of packed data.

Inputs are made or unpacked on the first run in $UNTUNED_DATA (default: a folder in the build directory):
data.py and images.c make ours; the Canterbury, Silesia and Kodak sets come from $UNTUNED_CORPORA (README.md says from
where) and are checked against SHA256SUMS. Sets that are not there are left out, and the tables say so.
$UNTUNED_PHOTOS: a folder of more PNG pictures, which the pages say more about. $FLEDGE_BIN: another fledge than target/release/fledge.
"""
import hashlib, io, json, os, shutil, statistics, subprocess, sys, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "modules"))
from common import FLEDGE as BUILT, machine, once, sh  # noqa: E402
from marks import TOL, mark_row  # noqa: E402

ROOT = os.path.realpath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.realpath(os.environ.get("FLEDGE_BIN", BUILT))
WORK = os.environ.get("UNTUNED_DATA", os.path.join(os.path.realpath(os.path.join(ROOT, "target")), "untuned"))
CORPORA = os.environ.get("UNTUNED_CORPORA", "/Volumes/KINGSTON/fledge-build/corpora")
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
OPT = dict((a[2:].split("=", 1) + [""])[:2] for a in sys.argv[1:] if a.startswith("--"))
GROUP, RUNS = ARGS[0], int(ARGS[1]) if len(ARGS) > 1 else 5
STAT, STAT_NAME = (min, "best") if "min" in OPT else (statistics.median, "median")
TUNED = {f"kodim{n:02}" for n in range(1, 25, 3)} | {"interface", "photo", "diagram", "sprites", "gradient", "tiles"}
COMPILED, INTERP = ["fledge --release", "rust", "c"], ["fledge interp", "fledge run", "python", "php", "node", "ruby"]


def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


def inputs():
    """makes or unpacks what is missing"""
    sums = dict(reversed(l.split()) for l in open(os.path.join(HERE, "SHA256SUMS")) if l.strip() and l[0] != "#")
    os.makedirs(WORK, exist_ok=True)
    stamp = os.path.join(WORK, "made")
    want = "".join(sha(os.path.join(HERE, f)) for f in sorted(os.listdir(HERE)) if f in ("data.py", "images.c", "held_out.h"))
    if not os.path.exists(stamp) or open(stamp).read() != want:
        sh([sys.executable, os.path.join(HERE, "data.py"), WORK])
        os.makedirs(os.path.join(WORK, "images"), exist_ok=True)
        held = os.path.join(HERE, "held_out.h")
        sh(["cc", "-O2", "-w", "-ffp-contract=off", "-I", os.path.join(ROOT, "vendor"), *([f'-DHELD_OUT="{held}"'] if os.path.exists(held) else []),
            os.path.join(HERE, "images.c"), "-o", os.path.join(WORK, "mkimages")])
        sh([os.path.join(WORK, "mkimages"), os.path.join(WORK, "images")])
        for d, _, fs in os.walk(WORK):
            for f in fs:
                rel = os.path.relpath(os.path.join(d, f), WORK).replace(os.sep, "/")
                if rel in sums and sha(os.path.join(d, f)) != sums[rel]:
                    sys.exit(f"{rel}: another checksum than in SHA256SUMS")
        open(stamp, "w").write(want)
    for name, arc in (("canterbury", "canterbury/cantrbry.zip"), ("silesia", "silesia/silesia.zip")):
        src, to = os.path.join(CORPORA, arc), os.path.join(WORK, name)
        if os.path.exists(src) and not os.path.exists(to):
            if sha(src) != sums[arc]:
                sys.exit(f"{src}: another checksum than in SHA256SUMS")
            with zipfile.ZipFile(src) as z:
                for e in z.infolist():
                    if "/" in e.filename or "\\" in e.filename or e.filename.startswith("."):
                        sys.exit(f"{src}: strange name {e.filename!r}")
                os.makedirs(to)
                for e in z.infolist():
                    with z.open(e) as i, open(os.path.join(to, e.filename), "wb") as o:
                        shutil.copyfileobj(i, o)
    k = os.path.join(CORPORA, "kodak")
    for f in sorted(os.listdir(k)) if os.path.isdir(k) else []:
        if f.endswith(".png") and sha(os.path.join(k, f)) != sums["kodak/" + f]:
            sys.exit(f"{f}: another checksum than in SHA256SUMS")


def files(folder, ext=""):
    d = os.path.join(WORK, folder)
    return [(f[: len(f) - len(ext)], os.path.join(d, f)) for f in sorted(os.listdir(d)) if f.endswith(ext)] if os.path.isdir(d) else []


def programs(name, tmp, folder=HERE, rust=None):
    """column -> command of the program NAME"""
    p, out = os.path.join(folder, name), {}
    x = os.path.join(tmp, name)
    sh([FLEDGE, "build", "--release", p + ".fdg", "-o", x + "-f"])
    out["fledge --release"] = [x + "-f"]
    target = os.path.join(os.path.realpath(os.path.join(ROOT, "target")), "untuned-rust", os.path.basename(folder))
    sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=rust or os.path.join(folder, "rust"))
    out["rust"] = [os.path.join(target, "release", name)]
    if os.path.exists(p + ".c"):
        src = open(p + ".c").read()
        flags = [w for l in src.split("\n") if l.startswith("// cflags:") for w in l.split(":", 1)[1].split()]
        if "// pkg-config:" in src:
            env = dict(os.environ)  # Homebrew on arm64 before an older one in /usr/local
            env["PKG_CONFIG_PATH"] = os.pathsep.join(["/opt/homebrew/lib/pkgconfig", env.get("PKG_CONFIG_PATH", "")])
            flags += sh(["pkg-config", "--cflags", "--libs", src.split("// pkg-config:")[1].split("\n")[0].strip()], env=env).split()
        sh(["cc", "-O3", "-w", "-I", os.path.join(ROOT, "vendor"), p + ".c", "-o", x + "-c", *flags, "-lm"])
        out["c"] = [x + "-c"]
    out["fledge interp"], out["fledge run"] = [FLEDGE, "run", "--interpret", p + ".fdg"], [FLEDGE, "run", p + ".fdg"]
    for col, cmd, ext in (("python", [sys.executable], "py"), ("php", ["php", "-d", "memory_limit=-1"], "php"), ("node", ["node"], "js"), ("ruby", ["ruby"], "rb")):
        if os.path.exists(f"{p}.{ext}") and shutil.which(cmd[0]):
            out[col] = [*cmd, f"{p}.{ext}"]
    return out


def sampling(path):
    """how a JPEG file samples its components: 4:4:4 is ((1, 1), (1, 1), (1, 1))"""
    d, i = open(path, "rb").read(), 2
    while d[i + 1] not in (0xC0, 0xC1, 0xC2):
        i += 2 + int.from_bytes(d[i + 2:i + 4], "big")
    return tuple((d[i + 11 + 3 * k] >> 4, d[i + 11 + 3 * k] & 15) for k in range(d[i + 9]))


def noise(v):
    q = statistics.quantiles(v, n=4) if len(v) > 1 else [1, 1, 1]
    return (q[2] - q[0]) / statistics.median(v) if len(v) > 1 else 0


def time_row(cmds, runs, free):
    """free: the outputs are sizes of packed data and may differ"""
    for c in cmds.values():
        once(c)
    t, out = {}, {}
    for _ in range(runs):
        for v, c in cmds.items():
            s, _, o = once(c)
            t.setdefault(v, []).append(s)
            out[v] = o
    if not free and len(set(out.values())) > 1:
        sys.exit(f"outputs differ: {out}\n{cmds}")
    return {v: STAT(x) * 1000 for v, x in t.items()}, max([TOL] + [noise(x) for x in t.values()])


REPORT = io.StringIO()


def say(s=""):
    print(s, flush=True)
    REPORT.write(s + "\n")


def table(title, rows, cols, fmt=None, marks=True, against=False):
    """rows: (name, {column: number}, tolerance). against: a last column with Fledge next to the smallest of the others"""
    if not rows:
        return
    say(f"\n### {title}\n\n| | " + " | ".join(cols) + (" | Fledge against the best other |" if against else " |") + "\n|---|" + "---:|" * (len(cols) + against))
    for name, vals, tol in rows:
        cells = [(fmt or ("{:.0f}" if vals[c] >= 100 else "{:.1f}")).format(vals[c]) if c in vals else "–" for c in cols]
        last = ""
        if against:
            best = min((c for c in cols if c in vals and not c.startswith("fledge")), key=vals.get)
            x = vals[cols[0]] / vals[best] - 1
            last = (f" a tie with {best} |" if abs(x) <= tol else f" {'wins' if x < 0 else 'loses'}: {100 * x:+.0f}% {best} |" if abs(x) >= 0.01 else f" {'wins' if x < 0 else 'loses'}: {100 * x:+.1f}% {best} |")
        say(f"| {name} | " + " | ".join(mark_row(cells, tol=tol) if marks else cells) + " |" + last)


def sets():
    """for the data groups: (name, [(label, path, large?)])"""
    if GROUP.startswith("gz") or GROUP == "size":
        yield "ours", [(n, p, n.endswith("-large")) for n, p in files("gz")]
        yield "Canterbury", [(n, p, os.path.getsize(p) > 100000) for n, p in files("canterbury")]
        yield "Silesia", [(n, p, True) for n, p in files("silesia")]
    elif GROUP in ("json", "csv"):
        yield "ours", [(n, p, n.endswith("-large")) for n, p in files(GROUP, "." + GROUP)]


def pictures(ext):
    out = [(n, p, n.endswith("-large")) for n, p in files("images", "." + ext)]
    k = os.path.join(CORPORA, "kodak")
    if ext == "png" and os.path.isdir(k):
        out += [(f[:-4], os.path.join(k, f), True) for f in sorted(os.listdir(k)) if f.endswith(".png")]
    tuned = [x for x in out if x[0].rsplit("-", 1)[0] in TUNED]
    groups = [("given to those who tuned", tuned), ("held back from them", [x for x in out if x not in tuned])]
    if ext == "png" and GROUP != "png-read" and os.environ.get("UNTUNED_PHOTOS"):
        d = os.environ["UNTUNED_PHOTOS"]
        groups.append(("photos of macOS, seen by nobody who tuned", [(f[:-4], os.path.join(d, f), True) for f in sorted(os.listdir(d)) if f.endswith(".png")]))
    return groups


def levels(tmp, rust):
    """size and write time of opaque pictures side by side"""
    pr, tool = programs("pic", tmp, rust=rust), differ(tmp)
    pr = {v: pr[v] for v in ("fledge --release", "python", "php") if v in pr}
    only, name = OPT.get("only", ""), {"python": "Pillow", "php": "PHP"}

    def run(v, p, level, k):
        size, ms = sh([*pr[v], "level", p, str(k), str(level)]).split()
        return int(size), float(ms)
    for part, items in pictures("png"):
        items, rows, ratios = [x for x in split(items, tool)[0] if only in x[0]], [], {}
        for n, p, big in items:
            k = RUNS if big else RUNS * 20
            own = run("fledge --release", p, 0, k)
            cells = [f"{own[0]} in {own[1]:.2f} ms"]
            for v in [v for v in pr if v != "fledge --release"]:
                at = {x: run(v, p, x, k) for x in range(1, 10)}
                near = min(at, key=lambda x: abs(at[x][1] / own[1] - 1) if at[x][1] > own[1] else abs(own[1] / at[x][1] - 1))
                for what, x in (("default", 6), ("nearest", near), ("highest", 9)):
                    s, ms = at[x]
                    cells.append(f"{s} in {ms:.2f} ms" + (f" (level {x})" if what == "nearest" else ""))
                    ratios.setdefault((v, what), []).append((s / own[0], ms / own[1]))
            rows.append(f"| {n} | " + " | ".join(cells) + " |")
            print(f"{n}: done", file=sys.stderr, flush=True)
        if not rows:
            continue
        heads = ["Fledge, its only level", *[f"{name[v]}, {w}" for v in pr if v in name for w in ("level 6, its default", "level nearest in time", "level 9, its highest")]]
        say(f"\n### PNG, {part}, opaque, the others given RGB: bytes and time of one write\n\n| | " + " | ".join(heads) + " |\n|---|" + "---:|" * len(heads))
        for r in rows:
            say(r)
        mean = lambda v: statistics.geometric_mean(v)  # noqa: E731
        say("| **geometric mean against Fledge** | 1 | " + " | ".join(f"{mean([a for a, _ in r]):.2f}x the size, {mean([b for _, b in r]):.2f}x the time" for r in ratios.values()) + " |")


def differ(tmp):
    x = os.path.join(tmp, "differ")
    sh(["cc", "-O2", "-w", "-I", os.path.join(ROOT, "vendor"), os.path.join(HERE, "differ.c"), "-o", x, "-lm"])
    return x


def split(items, tool):
    """the opaque pictures, and those with transparency"""
    opaque = [x for x in items if sh([tool, x[1]]).strip() == "opaque"]
    return opaque, [x for x in items if x not in opaque]


OPAQUE = [("opaque, all given the same RGBA data", "png"), ("opaque, the others given RGB", "rgb")]


def timed(title, groups, cmds, reps, free=lambda n: False):
    """free(name): the outputs may differ, as sizes of packed data do"""
    only = OPT.get("only", "")
    for part, items in groups:
        items = [x for x in items if only in x[0]]
        for large in (True, False):
            rows = []
            for n, p, big in items:
                if big != large:
                    continue
                k = reps(p) if large else 1
                row, tol = time_row({v: [*c(p), str(k)] if not n.startswith("regex ") else c(p) for v, c in cmds.items()}, RUNS if large else max(RUNS, 5) * 4, free(n))
                rows.append((f"{n} x{k}" if k > 1 else n, row, tol))
                print(f"{n}: done", file=sys.stderr, flush=True)
            what = "large files" if large else "small files, once in a fresh process"
            for kind, cols in (("compiled", COMPILED), ("interpreters", INTERP)):
                table(f"{title}, {part}: {what}, {kind}, ms", rows, [c for c in cols if c in cmds])


def main():
    inputs()
    tmp = os.path.join(WORK, "tmp")
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    say(f"<!-- bench/untuned/bench.py {' '.join(sys.argv[1:])} -->\n{machine()}; {STAT_NAME} of {RUNS} runs (small files: {max(RUNS, 5) * 4}).")
    bytes20 = lambda p: max(1, min(200, 20_000_000 // os.path.getsize(p)))  # noqa: E731
    rust = os.path.join(HERE, "rust")
    if GROUP in ("gz-pack", "gz-unpack"):
        pr, mode = programs("gz", tmp, rust=rust), GROUP[3:]
        groups = list(sets())
        if mode == "unpack":  # everyone unpacks the same files, packed by zlib
            for _, items in groups:
                for i, (n, p, big) in enumerate(items):
                    z = os.path.join(tmp, f"{n}-{i}.gz")
                    sh([*pr["c"], "save", p, z])
                    items[i] = (n, z, big)
        size = {p: max(1, min(200, 20_000_000 // max(1, int(once([*pr["c"], "unpack", p, "1"])[2])))) for _, it in groups for _, p, _ in it} if mode == "unpack" else None
        timed(f"gzip, {'packing at level 6' if mode == 'pack' else 'unpacking'}", groups, {v: (lambda p, c=c: [*c, mode, p]) for v, c in pr.items()},
              (lambda p: size[p]) if size else bytes20, free=lambda n: mode == "pack")
    elif GROUP in ("json", "csv"):
        pr = programs({"json": "walk", "csv": "cells"}[GROUP], tmp, rust=rust)
        timed(f"{GROUP}: parse and go through everything", list(sets()), {v: (lambda p, c=c: [*c, p]) for v, c in pr.items()}, bytes20)
    elif GROUP == "regex":
        folder = os.path.join(HERE, "..", "modules", "regex")
        for w in ("ips", "captures", "replace", "ignorecase"):
            pr = programs(w, tmp, folder=os.path.realpath(folder))
            items = [("regex " + n, p, n.endswith("-large")) for n, p in files("regex")]
            timed(f"regex {w}", [("ours", items)], {v: (lambda p, c=c: [*c, p]) for v, c in pr.items()}, lambda p: 1,
                  free=lambda n, w=w: w == "replace" and "alphabets" in n)  # its length is in characters in Python, Node and Ruby
    elif GROUP == "png-level":
        levels(tmp, rust)
    elif GROUP.startswith(("png-", "jpeg-")):
        kind, mode = GROUP.split("-")
        pr = programs("pic", tmp, rust=rust)
        if GROUP == "png-write":  # opaque pictures twice: Fledge finds out by itself that they need no alpha
            tool = differ(tmp)
            parts = [(name, *split(items, tool)) for name, items in pictures("png")]
            for what, arg in [*OPAQUE, ("with transparency", "png")]:
                timed("PNG, writing", [(f"{name}, {what}", alpha if what == "with transparency" else opaque) for name, opaque, alpha in parts],
                      {v: (lambda p, c=c: [*c, arg, p]) for v, c in pr.items()}, lambda p: 15 if "kodim" in p else 3, free=lambda n: True)
        else:
            arg = "read" if mode == "read" else kind
            timed(f"{kind.upper()}, {'reading' if mode == 'read' else 'writing'}", pictures("jpg" if GROUP == "jpeg-read" else "png"),
                  {v: (lambda p, c=c: [*c, arg, p]) for v, c in pr.items()}, lambda p: 15 if "kodim" in p else 3, free=lambda n: mode != "read")
    elif GROUP == "size":
        sizes(tmp, rust)
    else:
        sys.exit(__doc__)
    if OPT.get("md"):
        open(OPT["md"], "w").write(REPORT.getvalue())
    shutil.rmtree(tmp)


def sizes(tmp, rust):
    """bytes of what each one writes; every file is read back by another program and compared"""
    import gzip
    out = os.path.join(tmp, "out")
    gz = programs("gz", tmp, rust=rust)
    skip = {"fledge interp", "fledge run"}  # the same code as --release
    for part, items in sets():
        rows = []
        for n, p, _ in items:
            row = {}
            for v, c in gz.items():
                if v in skip:
                    continue
                sh([*c, "save", p, out])
                if gzip.decompress(open(out, "rb").read()) != open(p, "rb").read():
                    sys.exit(f"gzip of {n} by {v} does not come back right")
                row[v] = os.path.getsize(out)
            rows.append((f"{n} ({os.path.getsize(p):,} bytes)", row, 0.005))
        table(f"gzip level 6, {part}: bytes", rows, [c for c in COMPILED + INTERP if c in gz and c not in skip], "{:.0f}")
    tool = differ(tmp)
    pic = programs("pic", tmp, rust=rust)
    cols = [c for c in COMPILED + INTERP if c in pic and c not in skip]
    for part, items in pictures("png"):
        opaque, alpha = split(items, tool)
        for what, mode, its in [(*OPAQUE[0], opaque), (*OPAQUE[1], opaque), ("with transparency", "png", alpha)]:
            rows = []
            for n, p, _ in its:
                row = {}
                for v in cols:
                    sh([*pic[v], "save-" + mode, p, out + ".png"])
                    d = sh([tool, p, out + ".png"]).strip()
                    if d != "same" and not (v == "php" and d == "other alpha"):  # GD has 7 bits of alpha
                        sys.exit(f"PNG of {n} by {v}: {d}")
                    row[v] = os.path.getsize(out + ".png")
                rows.append((n, row, 0.005))
            fair = mode == "rgb" or what == "with transparency"
            table(f"PNG, {part}, {what}: bytes", rows, cols, "{:.0f}", marks=fair, against=fair)
    for part, items in pictures("png"):
        rows, quality = [], []
        for n, p, _ in items:
            row, q = {}, {}
            for v in cols:
                sh([*pic[v], "save-jpeg", p, out + ".jpeg"])
                d = sh([tool, p, out + ".jpeg"]).strip()
                row[v] = os.path.getsize(out + ".jpeg")
                if sampling(out + ".jpeg") != ((1, 1),) * 3:
                    sys.exit(f"JPEG of {n} by {v} is not 4:4:4: the others do more work")
                q[v] = 99.9 if d == "same" else float(d)
            rows.append((n, row, 0.005))
            quality.append((n, q))
        table(f"JPEG at quality 91, 4:4:4, {part}: bytes", rows, cols, "{:.0f}")
        if quality:
            say(f"\n### JPEG at quality 91, 4:4:4, {part}: PSNR in dB, higher is better\n\n| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
            for n, q in quality:
                say(f"| {n} | " + " | ".join(mark_row([f"{q[c]:.1f}" for c in cols], higher_better=True, tol=0.005)) + " |")


if __name__ == "__main__":
    main()
