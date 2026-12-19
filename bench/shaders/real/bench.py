#!/usr/bin/env python3
"""Real shaders: well-known shaders of open projects against their Fledge ports (bench/shaders/real/README.md).

Usage: bench/shaders/real/bench.py [runs] [--only a,b] [--sizes 1080p] [--no-gpu] [--cols slang,rust-gpu] [--test] [--sources] [--errors] [--keep]

macOS with Metal; needs naga, glslangValidator, spirv-cross, node with gpt-tokenizer (as bench/shaders).

Every version runs on Metal (tests/shaders/host/metalrun.m) on the same inputs (scene.py): the Fledge port as
`fledge shader --target msl` writes it, the port through SPIR-V (naga) and SPIRV-Cross, the original (GLSL or HLSL
through glslang, WGSL through naga, then SPIRV-Cross) and the upstream HLSL version where the project has one.
Resources are bound by the names the MSL gives them. GPU time: Metal's GPU timestamps of one command buffer with
one dispatch or draw, the median of `REPEAT`, then the best of the runs (other agents load the CPU, not the GPU).
The output of every version is compared with the original's.
"""
import array, atexit, json, os, re, shutil, signal, subprocess, sys, tempfile, time

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.realpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "bench"))
sys.path.insert(0, HERE)
from marks import mark_row  # noqa: E402
import scene  # noqa: E402
from shaders import SHADERS, PORTS, ORIG, UP  # noqa: E402
sys.path.insert(0, os.path.join(ROOT, "bench", "shaders"))
from tools import BUILDER, SLANGC, buffer_sizes, rustgpu_build, rustgpu_cmd, slang_layouts, slang_repack  # noqa: E402

FLEDGE = os.environ.get("FLEDGE_BIN") or os.path.join(ROOT, "target", "release", "fledge")
ARGS = sys.argv[1:]
RUNS = int(next((a for a in ARGS if a.isdigit()), 3))
ONLY = next((ARGS[i + 1].split(",") for i, a in enumerate(ARGS) if a == "--only"), None)
SIZES = next((ARGS[i + 1].split(",") for i, a in enumerate(ARGS) if a == "--sizes"), None)
GPU = "--no-gpu" not in ARGS
# --cols a,b: only these columns (and the original, the reference); nothing written
ONLY_COLS = next((ARGS[i + 1].split(",") for i, a in enumerate(ARGS) if a == "--cols"), None)
# --test: every version once at a small size (each shader's `test` size), outputs compared, nothing written
TEST = "--test" in ARGS
# --sources: only the tokens and lines of the sources (no GPU, no compile times), kept with the earlier rows
SOURCES = "--sources" in ARGS
# --errors: one run of every version at every size, only how far the outputs are from the original's is kept
ERRORS = "--errors" in ARGS
GPU = GPU and not SOURCES
REPEAT = 2 if TEST else 30
TMP = tempfile.mkdtemp(prefix="realshaders-")
# up to 900 MB of inputs and pictures: removed at the end, also after an error, Ctrl-C or `kill`; --keep leaves it
if "--keep" in ARGS:
    print(f"kept: {TMP}", file=sys.stderr)
else:
    atexit.register(shutil.rmtree, TMP, ignore_errors=True)
    for _sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(_sig, lambda n, _: sys.exit(128 + n))
COLS = ["fledge", "fledge via SPIR-V", "original", "hlsl", "slang", "slang via SPIR-V", "rust-gpu"]
# a test run on a machine without slangc or the rust-gpu builder (tools.py) leaves their columns out and says so
MISSING = []
if TEST:
    MISSING = [c for c, f in (("slang", SLANGC), ("slang via SPIR-V", SLANGC), ("rust-gpu", BUILDER)) if not os.path.exists(f)]
    if MISSING:
        print(f"SKIP real shaders of {', '.join(MISSING)}: no slangc or rust-gpu builder (SHADER_TOOLS, RUSTGPU_TARGET; bench/shaders/tools.py)")
        ONLY_COLS = [c for c in ONLY_COLS or COLS if c not in MISSING]
STAGE = {"comp": "comp", "frag": "frag", "vert": "vert"}


def sh(cmd, **kw):
    r = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"{' '.join(map(str, cmd))}:\n{r.stdout}{r.stderr}")
    return r.stdout


def best_wall(cmd, n=10):
    # ["touch", FILE] before a command (rust-gpu) is not timed: it makes cargo build the shader crate again
    pre = cmd[0] if isinstance(cmd[0], list) else None
    cmd = cmd[1] if pre else cmd
    ts = []
    for _ in range(n):
        if pre:
            os.utime(pre[1])
        t = time.perf_counter()
        sh(cmd)
        ts.append((time.perf_counter() - t) * 1000)
    return min(ts)


# ---------------------------------------------------------------------------------------------------------
# building each version: MSL for Metal, the compile commands, the source files for tokens

def spirv_cross(spv, entry, out, by_binding=False):
    # by the binding numbers; push constants (descriptor set ~0, binding 0) at buffer 30, apart from them
    extra = ["--msl-decoration-binding", "--msl-resource-binding", "4294967295", "0", "30", "0", "0"] if by_binding else []
    open(out, "w").write(sh(["spirv-cross", "--msl", "--msl-version", "20300", spv, "--entry", entry] + extra))
    return out


BINDINGS = {}  # shader -> {binding: Fledge parameter}: names of the resources of `fledge via SPIR-V`
SLANG = {}  # shader -> (SPIR-V layouts, Metal layouts) of the buffers of the Slang port


def front(s, which):
    """The command that compiles the original (or the upstream HLSL) to SPIR-V, and its output."""
    o = s[which]
    out = os.path.join(TMP, f"{s['name']}.{which}.spv")
    lang = o["lang"]
    if lang == "wgsl":
        return ["naga", o["file"], out], out
    cmd = ["glslangValidator", "-V", "--target-env", "vulkan1.1"]
    if lang == "hlsl":
        cmd += ["-D", "-e", o["entry"]]
    if lang == "hlsl":
        # registers b0, t0 and u0 all become binding 0: move the textures and the images apart
        cmd += ["--stb", "8", "--suavb", "16"]
    cmd += ["-S", s["stage"]] + [f"-D{d}" for d in o.get("defines", [])]
    cmd += [f"-I{d}" for d in o.get("include", [])] + [o["file"], "-o", out]
    return cmd, out


def build(s):
    """{column: (msl path, entry name)} and {column: compile command}."""
    name, w = s["name"], os.path.join(TMP, s["name"])
    fdg = os.path.join(PORTS, f"{name}.fdg")
    out, cc = {}, {}
    cc["fledge"] = [FLEDGE, "shader", fdg, "--target", "msl", "-o", w + ".fledge.metal"]
    sh(cc["fledge"])
    out["fledge"] = (w + ".fledge.metal", s["entry"])
    cc["fledge via SPIR-V"] = [FLEDGE, "shader", fdg, "--target", "spirv", "-o", w + ".fledge.spv"]
    sh(cc["fledge via SPIR-V"])
    # naga's SPIR-V names buffers _NN: bind them by the binding numbers, which follow the Fledge parameters
    out["fledge via SPIR-V"] = (spirv_cross(w + ".fledge.spv", s["entry"], w + ".fspv.metal", True), None)
    wgsl = sh([FLEDGE, "shader", fdg, "--target", "wgsl", "-o", "/dev/stdout"])
    BINDINGS[name] = {int(b): n for b, n in re.findall(rf"@binding\((\d+)\) var(?:<[^>]*>)? {s['entry']}_(\w+)", wgsl)}
    for col in ("original", "hlsl"):
        if col not in s:
            continue
        cmd, spv = front(s, col)
        sh(cmd)
        cc[col] = cmd
        entry = s[col].get("spv_entry", "main" if s[col]["lang"] == "glsl" else s[col].get("entry", "main"))
        out[col] = (spirv_cross(spv, entry, f"{w}.{col}.metal", True), None)
    # Slang (slangc's own MSL; and SPIR-V through SPIRV-Cross) and rust-gpu ports, where they exist; their resources
    # are declared in the order of the Fledge parameters, so they take the same binding numbers (or `port_bindings` has them)
    slang = os.path.join(PORTS, f"{name}.slang")
    if os.path.exists(slang) and (not ONLY_COLS or {"slang", "slang via SPIR-V"} & set(ONLY_COLS)):
        cc["slang"] = [SLANGC, slang, "-target", "metal", "-line-directive-mode", "none", "-o", w + ".slang.metal"]
        sh(cc["slang"])
        out["slang"] = (w + ".slang.metal", s["entry"])
        cc["slang via SPIR-V"] = [SLANGC, slang, "-target", "spirv", "-fvk-use-entrypoint-name", "-o", w + ".slang.spv"]
        sh(cc["slang via SPIR-V"])
        out["slang via SPIR-V"] = (spirv_cross(w + ".slang.spv", s["entry"], w + ".sspv.metal", True), None)
        SLANG[name] = (slang_layouts(slang, "spirv"), slang_layouts(slang, "metal"))
    if os.path.exists(os.path.join(PORTS, f"{name}.rs")) and (not ONLY_COLS or "rust-gpu" in ONLY_COLS):
        rustgpu_build(name, w + ".rust.spv")
        cc["rust-gpu"] = [["touch", os.path.join(PORTS, f"{name}.rs")], rustgpu_cmd(name, w + ".rust.spv")]
        out["rust-gpu"] = (spirv_cross(w + ".rust.spv", s["entry"], w + ".rust.metal", True), None)
    for col, (path, e) in list(out.items()):
        if e is None:
            m = re.search(r"^(?:kernel|vertex|fragment) [^\n(]*?(\w+)\(", open(path).read(), re.M)
            out[col] = (path, m.group(1))
    return out, cc


def signature(path, entry):
    """The resources of an MSL entry point: [(kind, index, name)]."""
    src = open(path).read()
    m = re.search(rf"\b{entry}\((.*?)\)\s*\{{", src, re.S)
    res = []
    for p in m.group(1).split(","):
        r = re.search(r"(\w+)\s*\[\[(buffer|texture|sampler)\((\d+)\)\]\]", p)
        if r:
            res.append((r.group(2), int(r.group(3)), r.group(1)))
    return res


# ---------------------------------------------------------------------------------------------------------
# running on Metal

METALRUN = os.path.join(TMP, "metalrun")


def write_inputs(s, size):
    """Writes the inputs of a size; gives {logical: metalrun argument without the index}."""
    d = os.path.join(TMP, "in")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    args = {}
    for k, (kind, v) in s["res"](size).items():
        p = os.path.join(d, k.replace(".", "_"))
        if kind == "buf":
            open(p, "wb").write(v if isinstance(v, bytes) else np.ascontiguousarray(v).tobytes())
            args[k] = ("buf", p)
        elif kind == "tex":
            v = np.ascontiguousarray(v, np.float32)
            v.tofile(p)
            args[k] = ("tex", f"{v.shape[1]}:{v.shape[0]}:{p}")
        elif kind == "img":
            args[k] = ("img", f"{v[0]}:{v[1]}:{p}.out")
        elif kind == "cube":
            n, levels, data = v
            np.ascontiguousarray(data, np.float32).tofile(p)
            args[k] = ("cube", f"{n}:{levels}:{p}")
        else:
            args[k] = ("smp", v)
    return args


def bind(s, col, path, entry, args, run_dir):
    """metalrun's resource arguments for this version, by the names in its MSL."""
    alias = s.get("alias", {}).get(col if col in ("original", "hlsl") else "fledge", {})
    out, files, sizes = [], {}, {}
    for kind, idx, name in signature(path, entry):
        if name == "spvBufferSizeConstants":
            continue
        # by name, or by kind and binding (alias "buffer:4") where SPIRV-Cross names a block _NN
        if col in ("fledge via SPIR-V", "slang via SPIR-V", "rust-gpu"):
            names = BINDINGS[s["name"]] if col == "fledge via SPIR-V" else {**BINDINGS[s["name"]], **s.get("port_bindings", {})}
            n = names.get(idx, name)
        elif col == "slang":
            # slangc names a global `x` x_N in the entry point
            n = re.sub(r"_\d+$", "", name)
        else:
            n = alias.get(name, alias.get(f"{kind}:{idx}", name))
        if n not in args:
            sys.exit(f"{s['name']} {col}: no input for {kind} `{name}` of {path}; inputs: {list(args)}")
        k, v = args[n]
        if k == "buf":
            # every version gets its own copy: buffers are written back
            p = os.path.join(run_dir, n.replace(".", "_"))
            shutil.copyfile(v, p)
            if col == "slang":
                # Slang's MSL wants Metal's layout (a float3 takes 16 bytes), as its reflection gives it
                spv, metal = SLANG[s["name"]]
                open(p, "wb").write(slang_repack(open(v, "rb").read(), spv[n], metal[n]))
            v = p
            files[n] = p + ".out"
            sizes[idx] = os.path.getsize(p)
        elif k == "img":
            files[n] = v.rsplit(":", 1)[1]
        out.append(f"{k}@{idx}:{v}")
    extra = buffer_sizes(open(path).read(), sizes, os.path.join(run_dir, "sizes"))
    return out + [extra] * bool(extra), files


def run(s, col, msl, size, args, repeat):
    """One version on Metal: the median GPU ms of `repeat` and the paths of the outputs by logical name."""
    path, entry = msl[col]
    run_dir = os.path.join(TMP, "run")
    shutil.rmtree(run_dir, ignore_errors=True)
    os.makedirs(run_dir)
    res, files = bind(s, col, path, entry, args, run_dir)
    if s["kind"] == "compute":
        src = open(path).read()
        tg = s["tg"]
        # Slang writes the attribute [[kernel]], the same as the keyword kernel that metalrun looks for
        src = re.sub(rf"^\[\[kernel\]\] void {entry}\(", f"kernel void {entry}(", src, flags=re.M)
        src = re.sub(rf"^(kernel void {entry}\()", f"// workgroup size {tg[0]} {tg[1]} {tg[2]}\n\\1", src, count=1, flags=re.M)
        k = os.path.join(run_dir, "k.metal")
        open(k, "w").write(src)
        cmd = [METALRUN, "--repeat", str(repeat), k, "compute", entry, *map(str, s["grid"](size)), *res]
    else:
        w, h = s["target"](size)
        targets = [os.path.join(run_dir, f"target{i}.out") for i in range(s.get("targets", 1))]
        for i, t in enumerate(targets):
            files[f"target{i}"] = t
        # Slang's MSL names the varyings by semantic (user(TEXCOORD)): its passes take the Slang port of the vertex shader
        vs = os.path.join(TMP, "fullscreen.slang.metal" if col == "slang" else "fullscreen.metal")
        cmd = [METALRUN, "--repeat", str(repeat)] + ["--r32"] * s.get("r32", False) + [path, "render", f"vs@{vs}", entry, str(w), str(h), ",".join(targets), *res]
    ms = float(sh(cmd).split()[0])
    return ms, files


def compare(s, got, want):
    """How far the output is from the original's: {over: share of the values beyond tol relative to max(1, |want|),
    abs: the largest difference, rel: the largest one relative to max(1, |want|), ok: at most `frac` are beyond}."""
    a, b = np.fromfile(got, np.float32), np.fromfile(want, np.float32)
    if "lanes" in s:
        a, b = a.reshape(-1, 4)[:, s["lanes"]], b.reshape(-1, 4)[:, s["lanes"]]
    if a.shape != b.shape:
        sys.exit(f"{s['name']}: {a.size} values, not {b.size}")
    if s.get("as_") == "u32":
        a, b = a.view(np.uint32), b.view(np.uint32)
    a, b = a.astype(np.float64), b.astype(np.float64)
    diff = np.abs(a - b)
    rel = diff / np.maximum(1.0, np.abs(b))
    over = int((~(rel <= s.get("tol", 1e-4))).sum())
    return {"over": over / b.size, "abs": float(diff.max()), "rel": float(rel.max()), "ok": over <= s.get("frac", 0) * b.size}


# ---------------------------------------------------------------------------------------------------------
# sources: tokens and lines

def trim_c(text, entry):
    """Preprocessed GLSL or HLSL with only the functions that the entry point reaches, as a person would keep."""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = "\n".join(re.sub(r"//.*$", "", l).rstrip() for l in text.split("\n"))
    text = "\n".join(l for l in text.split("\n") if l.strip() and not l.lstrip().startswith("#line"))
    # top-level items, split at the braces of depth 0
    items, depth, cur = [], 0, ""
    for ch in text:
        cur += ch
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                items.append(cur)
                cur = ""
        elif ch == ";" and depth == 0:
            items.append(cur)
            cur = ""
    items.append(cur)
    funcs = {}
    for i, it in enumerate(items):
        m = re.match(r"\s*(?:\[[^\]]*\]\s*|@\w+(?:\([^)]*\))?\s*)*[\w<>, ]+?\s+(\w+)\s*\([^;{]*\)\s*(?::\s*\w+\s*|->[^{;]*)?\{", it, re.S)
        if m and m.group(1) not in ("struct", "cbuffer"):
            funcs.setdefault(m.group(1), []).append(i)
    keep, todo = set(), [entry]
    while todo:
        f = todo.pop()
        for i in funcs.get(f, []):
            if i not in keep:
                keep.add(i)
                todo += [w for w in re.findall(r"\b(\w+)\s*\(", items[i]) if w in funcs]
    used = {i for idxs in funcs.values() for i in idxs}
    out = "".join(it for i, it in enumerate(items) if i in keep or i not in used)
    return "\n".join(l for l in out.split("\n") if l.strip())


def source_of(s, which):
    """A file with the source of the original as counted: preprocessed and trimmed for GLSL and HLSL."""
    o = s[which]
    out = os.path.join(TMP, f"{s['name']}.{which}.counted.{o['lang']}")
    if o["lang"] == "wgsl":
        open(out, "w").write(trim_c(open(o["file"]).read(), o.get("entry", s["entry"])))
        return out
    cmd = ["glslangValidator", "-E"] + (["-D"] if o["lang"] == "hlsl" else []) + ["-S", s["stage"]]
    cmd += [f"-D{d}" for d in o.get("defines", [])] + [f"-I{d}" for d in o.get("include", [])] + [o["file"]]
    text = sh(cmd)
    open(out, "w").write(trim_c(text, o.get("entry", "main")))
    return out


def lines(path):
    t = re.sub(r"/\*.*?\*/", "", open(path).read(), flags=re.S)
    return sum(1 for l in t.split("\n") if re.sub(r"//.*$", "", l).strip())


# ---------------------------------------------------------------------------------------------------------

def machine():
    cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"]).strip()
    return f"{cpu}, macOS {sh(['sw_vers', '-productVersion']).strip()}"


def table(title, chart, unit, rows, cols, fmt, caption, errors=()):
    """A cell whose output is beyond the tolerance (errors) gets a dagger and is not ranked."""
    if not rows:
        return f"### {title}\n\nNot measured yet for the current ports.\n"
    errors = dict(errors)
    out = [f"### {title}\n", f'<!-- chart: {chart} unit="{unit}" title="{title}" caption="{caption}" -->']
    out.append("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        bad = {c for c, e in errors.get(name, {}).items() if not e["ok"]}
        cells = mark_row([fmt.format(vals[c]) + "†" * (c in bad) if c in vals else "–" for c in cols])
        out.append(f"| {name} | " + " | ".join(cells) + " |")
    if any(not e["ok"] for errs in errors.values() for e in errs.values()):
        out.append("\n† The output is beyond the tolerance, see the next table; the time is not ranked.")
    return "\n".join(out) + "\n"


def error_table(errors):
    if not errors:
        return ""
    cols = [c for c in COLS if c != "original"]
    out = ["### largest difference from the original\n",
           "Absolute / relative to max(1, |original|); a row that fails its tolerance also shows the share of values beyond it.\n",
           "| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols)]
    for name, errs in errors:
        cells = [f"{e['abs']:.2g} / {e['rel']:.2g}" + ("" if e["ok"] else f" † {e['over']:.3%}") for e in errs.values()]
        cells = dict(zip(errs, cells))
        out.append(f"| {name} | " + " | ".join(cells.get(c, "–") for c in cols) + " |")
    return "\n".join(out) + "\n"


def main():
    sh(["clang", "-fobjc-arc", "-O2", os.path.join(ROOT, "tests", "shaders", "host", "metalrun.m"), "-framework", "Metal",
        "-framework", "Foundation", "-o", METALRUN])
    sh([FLEDGE, "shader", os.path.join(PORTS, "fullscreen.fdg"), "--target", "msl", "-o", os.path.join(TMP, "fullscreen.metal")])
    if "slang" not in MISSING and not SOURCES:
        sh([SLANGC, os.path.join(PORTS, "fullscreen.slang"), "-target", "metal", "-line-directive-mode", "none", "-o",
            os.path.join(TMP, "fullscreen.slang.metal")])
    gpu, errors, comp, toks, nlines = [], [], [], [], []
    loads = []
    for s in SHADERS:
        if ONLY and s["name"] not in ONLY:
            continue
        msl, cc = ({}, {}) if SOURCES else build(s)
        cols = [c for c in COLS if c in msl and (not ONLY_COLS or c in ONLY_COLS or c == "original")]
        for label, size in [("test", s.get("test", (192, 108)))] if TEST else s["sizes"]:
            if not GPU or (SIZES and label not in SIZES):
                continue
            args = write_inputs(s, size)
            times = {}
            loads.append(os.getloadavg()[0])
            # round by round: every version once a round, each round starting at the next one and every other round
            # backwards, so that no version always runs first or after the same neighbour
            order, outs = ["original"] + [c for c in cols if c != "original"], {}
            for r in range(1 if TEST or ERRORS else RUNS):
                k = r % len(order)
                now = order[k:] + order[:k]
                for col in now[::-1] if r % 2 else now:
                    ms, files = run(s, col, msl, size, args, 2 if ERRORS else REPEAT)
                    times[col] = min(ms, times.get(col, ms))
                    if col not in outs:
                        outs[col] = os.path.join(TMP, f"out.{len(outs)}")
                        shutil.copyfile(files[s["out"]], outs[col])
            ref, times, errs = outs["original"], {c: times[c] for c in order}, {}
            for col in order[1:]:
                e = errs[col] = compare(s, outs[col], ref)
                if e["ok"]:
                    continue
                msg = f"{s['name']} {label}, {col}: {e['over']:.3%} of the values are beyond the tolerance (largest {e['abs']:.3g})"
                # rounding just past the allowed share: the row is kept and the failure is shown in the tables
                if TEST or not e["over"] <= 0.01:
                    sys.exit(msg)
                print(msg, file=sys.stderr)
            errors.append((f"{s['name']} {label}", errs))
            gpu.append((f"{s['name']} {label}", times))
            print(f"{s['name']} {label}: " + ", ".join(f"{c} {t:.3f}" for c, t in times.items()), file=sys.stderr, flush=True)
            shutil.rmtree(os.path.join(TMP, "in"), ignore_errors=True)
            shutil.rmtree(os.path.join(TMP, "run"), ignore_errors=True)
        if TEST or ONLY_COLS or ERRORS:
            continue
        if not SOURCES:
            comp.append((s["name"], {c: best_wall(cmd) for c, cmd in cc.items()}))
        files = {"fledge": os.path.join(PORTS, f"{s['name']}.fdg")}
        for col, ext in (("slang", "slang"), ("rust-gpu", "rs")):
            if os.path.exists(os.path.join(PORTS, f"{s['name']}.{ext}")):
                files[col] = os.path.join(PORTS, f"{s['name']}.{ext}")
        for col in ("original", "hlsl"):
            if col in s:
                files[col] = source_of(s, col)
        counts = json.loads(sh(["node", os.path.join(ROOT, "bench", "shaders", "tokens.cjs"), *files.values()]))
        toks.append((s["name"], {c: counts[f] for c, f in files.items()}))
        nlines.append((s["name"], {c: lines(f) for c, f in files.items()}))
    if TEST or ONLY_COLS:
        print(f"real shaders: {len(gpu)} agree with their originals")
        return
    # rows of earlier calls (--only) are kept in results.json; the tables are in the order of SHADERS
    store = os.path.join(HERE, "results.json")
    old = json.load(open(store)) if os.path.exists(store) else {}
    for key, rows in [("gpu", [] if ERRORS else gpu), ("errors", errors), ("comp", comp), ("toks", toks), ("lines", nlines)]:
        d = dict(old.get(key, []))
        if key in ("gpu", "errors"):
            names = {n.rsplit(" ", 1)[0] for n, _ in rows}
            d = {k: v for k, v in d.items() if k.rsplit(" ", 1)[0] not in names}
        d.update(dict(rows))
        order = [f"{x['name']} {label}" for x in SHADERS for label, _ in x["sizes"]] if key in ("gpu", "errors") else [x["name"] for x in SHADERS]
        old[key] = sorted(d.items(), key=lambda kv: order.index(kv[0]))
    old.setdefault("loads", [])
    if not ERRORS:
        old["loads"] = sorted(set(old["loads"] + [round(x) for x in loads]))
    json.dump(old, open(store, "w"), indent=0)
    loads = old["loads"]
    load = f"load {min(loads):.0f} to {max(loads):.0f}" if loads else f"load {os.getloadavg()[0]:.0f}"
    cap = f"{machine()}, {time.strftime('%Y-%m-%d')}, {load}"
    src_cols = ["fledge", "original", "hlsl", "slang", "rust-gpu"]
    md = [f"Measured on {cap}; GPU time: best of {RUNS} runs of the median of {REPEAT} dispatches or draws; compile time: best of 10.\n"]
    md.append(table("GPU time, ms", "real-shaders-gpu-time", " ms", old["gpu"], COLS, "{:.3g}", cap, old.get("errors", ())))
    md.append(error_table(old.get("errors", ())))
    md.append(table("compile time, ms", "real-shaders-compile-time", " ms", old["comp"], COLS, "{:.1f}", cap))
    md.append(table("source, tokens (o200k_base)", "real-shaders-tokens", "", old["toks"], src_cols, "{:.0f}", cap))
    md.append(table("source, lines", "real-shaders-lines", "", old["lines"], src_cols, "{:.0f}", cap))
    out = os.path.join(HERE, "results.md")
    open(out, "w").write("\n".join(md))
    print("\n".join(md))

if __name__ == "__main__":
    main()
