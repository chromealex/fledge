#!/usr/bin/env python3
"""Benchmark of GPU shaders: Fledge against the same shaders written by hand in MSL, WGSL, GLSL, HLSL, Slang and
Rust (rust-gpu).

Usage: bench/shaders/bench.py [runs] [--min]  (macOS with Metal; needs naga, glslangValidator, spirv-cross, node;
                                               slangc and rust-gpu: see tools.py)

Shaders (bench/shaders/src): blur (5 x 5 Gaussian, texture to image, 2048 x 2048), mandel (Mandelbrot, 256
iterations, 2048 x 2048), pbr (a lit sphere in a fragment shader, 2048 x 2048), reduce (sum of 16M floats, each
of 64k invocations adds every 64k-th), particles (one step of 4M particles).
Every version runs on Metal: Fledge and MSL as they are, the rest through SPIR-V (naga for WGSL, glslang for GLSL
and HLSL, slangc for "slang via SPIR-V", rust-gpu for Rust) and SPIRV-Cross to MSL; "slang" is slangc's own MSL.
"fledge via SPIR-V" takes the SPIR-V road too. GPU time is the median of `repeat`
dispatches by Metal's GPU timestamps; the outputs of all versions are compared with the hand-written MSL.
"""
import functools, json, os, re, shutil, statistics, struct, subprocess, sys, tempfile, time, array

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "modules"))
from common import FLEDGE, RUNS, STAT, STAT_NAME, table, lines, machine
from tools import SLANGC, buffer_sizes, rustgpu_build, rustgpu_cmd, slang_layouts, slang_repack

SRC = os.path.join(HERE, "src")
TMP = tempfile.mkdtemp()
REPEAT = 100
COLS = ["fledge", "fledge via SPIR-V", "msl", "wgsl", "glsl", "hlsl", "slang", "slang via SPIR-V", "rust-gpu"]
N = 2048


def sh(cmd, **kw):
    r = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"{' '.join(cmd)}: {r.stdout}{r.stderr}")
    return r.stdout


def floats(vals):
    return array.array("f", vals).tobytes()


def ints(vals):
    return array.array("i", vals).tobytes()


# name: (kind, entries {stage: entry}, workgroup, grid or size, resources, output to compare, tolerance, share)
pixels = [((x * 7 + y * 13) % 17) / 17 for y in range(N) for x in range(N)]
SHADERS = {
    "blur": ("compute", {"comp": "blur"}, (8, 8, 1), (N, N, 1),
             [("tex", floats(v for p in range(N * N) for v in (pixels[p], (p % N) / N, (p // N) / N, 1.0))), ("img", None), ("smp", "nearest")],
             1, 1e-4, 0),
    "mandel": ("compute", {"comp": "mandel"}, (8, 8, 1), (N, N, 1),
               [("buf", ints([N, N, 256, 0])), ("buf", bytes(4 * N * N))], 1, 1e-4, 0.001),
    "pbr": ("render", {"vert": "vs", "frag": "fs"}, None, (N, N),
            [("buf", floats([0.5, 0.7, 1.0, 0.4, 3.0, 2.8, 2.5, 0.3, 0.9, 0.3, 0.2, 0]))], "target", 1e-3, 0.001),
    "reduce": ("compute", {"comp": "reduce"}, (64, 1, 1), (65536, 1, 1),
               [("buf", ints([N * N * 4, 65536, 0, 0])), ("buf", floats((j % 1000) * 0.001 for j in range(N * N * 4))),
                ("buf", bytes(4 * 65536))], 2, 1e-4, 0),
    "particles": ("compute", {"comp": "update"}, (64, 1, 1), (N * N, 1, 1),
                  [("buf", floats([0.016, 9.8, 0, 0])[:8] + ints([N * N, 0])),
                   ("buf", floats(v for i in range(N * N) for v in (i * 1e-4, 0.02 * (i % 7), -i * 1e-4, 1, 1, (i % 100) * 0.01 - 1, 0.5, 0)))],
                  1, 1e-4, 0),
}
STAGE = {"comp": "comp", "vert": "vert", "frag": "frag"}


def spirv_cross(spv, entry, out, flip=False):
    # naga turns y for Vulkan's clip space, glslang does not; --flip-vert-y turns it back for Metal
    msl = sh(["spirv-cross", "--msl", "--msl-version", "20100", spv, "--entry", entry] + ["--flip-vert-y"] * flip)
    open(out, "w").write(msl)
    return out


def versions(name):
    """MSL files for Metal for each column: {column: {stage: (path, entry)}}, and SPIR-V sizes."""
    kind, entries = SHADERS[name][:2]
    out, spv_size = {}, {}
    w = os.path.join(TMP, name)
    sh([FLEDGE, "shader", f"{SRC}/{name}.fdg", "--target", "msl", "-o", w + ".fledge.metal"])
    out["fledge"] = {st: (w + ".fledge.metal", e) for st, e in entries.items()}
    out["msl"] = {st: (f"{SRC}/{name}.metal", e) for st, e in entries.items()}
    sh([FLEDGE, "shader", f"{SRC}/{name}.fdg", "--target", "spirv", "-o", w + ".fledge.spv"])
    sh(["naga", f"{SRC}/{name}.wgsl", w + ".wgsl.spv"])
    spv_size["fledge"] = os.path.getsize(w + ".fledge.spv")
    spv_size["wgsl"] = os.path.getsize(w + ".wgsl.spv")
    for col, spv in (("fledge via SPIR-V", w + ".fledge.spv"), ("wgsl", w + ".wgsl.spv")):
        out[col] = {st: (spirv_cross(spv, e, f"{w}.{col[:6]}.{st}.metal", True), e) for st, e in entries.items()}
    glsl, hlsl, gsize, hsize = {}, {}, 0, 0
    for st, e in entries.items():
        src = f"{SRC}/{name}.{st}"
        sh(["glslangValidator", "-V", src, "-o", f"{w}.{st}.glsl.spv"])
        glsl[st] = (spirv_cross(f"{w}.{st}.glsl.spv", "main", f"{w}.glsl.{st}.metal"), None)
        gsize += os.path.getsize(f"{w}.{st}.glsl.spv")
        sh(["glslangValidator", "-D", "-V", "-S", STAGE[st], "-e", e, f"{SRC}/{name}.hlsl", "-o", f"{w}.{st}.hlsl.spv"])
        hlsl[st] = (spirv_cross(f"{w}.{st}.hlsl.spv", e, f"{w}.hlsl.{st}.metal"), None)
        hsize += os.path.getsize(f"{w}.{st}.hlsl.spv")
    out["glsl"], out["hlsl"] = glsl, hlsl
    spv_size["glsl"], spv_size["hlsl"] = gsize, hsize
    # Slang: its own MSL, and SPIR-V through SPIRV-Cross; all entry points of the file in one module
    sh([SLANGC, f"{SRC}/{name}.slang", "-target", "metal", "-line-directive-mode", "none", "-o", w + ".slang.metal"])
    out["slang"] = {st: (w + ".slang.metal", e) for st, e in entries.items()}
    sh([SLANGC, f"{SRC}/{name}.slang", "-target", "spirv", "-fvk-use-entrypoint-name", "-o", w + ".slang.spv"])
    out["slang via SPIR-V"] = {st: (spirv_cross(w + ".slang.spv", e, f"{w}.slangspv.{st}.metal"), e) for st, e in entries.items()}
    spv_size["slang"] = os.path.getsize(w + ".slang.spv")
    # rust-gpu: SPIR-V (spirv-builder, release) through SPIRV-Cross, like "fledge via SPIR-V"
    rustgpu_build(name, w + ".rust.spv")
    out["rust-gpu"] = {st: (spirv_cross(w + ".rust.spv", e, f"{w}.rust.{st}.metal"), e) for st, e in entries.items()}
    spv_size["rust-gpu"] = os.path.getsize(w + ".rust.spv")
    # the entry names SPIRV-Cross gives (main becomes main0)
    for col in out:
        for st, (path, e) in out[col].items():
            if e is None or col not in ("fledge", "msl", "slang"):
                src = open(path).read()
                m = re.search(r"^(?:kernel|vertex|fragment) [^\n(]*?(\w+)\(", src, re.M)
                out[col][st] = (path, m.group(1))
    return out, spv_size


@functools.cache
def slang_buffers(name):
    """Per buffer of the shader, in order: (SPIR-V layout, Metal layout) of its Slang parameter."""
    src = f"{SRC}/{name}.slang"
    m, v = slang_layouts(src, "metal"), slang_layouts(src, "spirv")
    return [(v[p], m[p]) for p in sorted(m, key=lambda p: m[p][0])]


def run(name, files, repeat, col=None):
    """Runs one version on Metal; returns the median GPU ms and the output bytes."""
    kind, entries, tg, grid, res = SHADERS[name][:5]
    w = os.path.join(TMP, f"{name}.run")
    os.makedirs(w, exist_ok=True)
    args, outs, sizes = [], [], {}
    layouts = iter(slang_buffers(name)) if col == "slang" else None
    for i, (k, data) in enumerate(res):
        p = os.path.join(w, f"r{i}")
        if k == "buf":
            if layouts:
                # Slang's MSL wants its buffers in Metal's layout, as its reflection gives it
                data = slang_repack(data, *next(layouts))
            open(p, "wb").write(data)
            sizes[len(sizes)] = len(data)
            args.append("buf:" + p)
            outs.append(p + ".out")
        elif k == "tex":
            open(p, "wb").write(data)
            args.append(f"tex:{N}:{N}:{p}")
        elif k == "img":
            args.append(f"img:{N}:{N}:{p}.out")
            outs.append(p + ".out")
        else:
            args.append("smp:" + data)
    if kind == "compute":
        path, e = files["comp"]
        # metalrun takes the threadgroup size from a comment above the kernel
        src = open(path).read()
        # Slang writes the attribute [[kernel]], the same as the keyword kernel that metalrun looks for
        src = re.sub(rf"^\[\[kernel\]\] void {e}\(", f"kernel void {e}(", src, flags=re.M)
        src = re.sub(rf"^(kernel void {e}\()", f"// workgroup size {tg[0]} {tg[1]} {tg[2]}\n\\1", src, count=1, flags=re.M)
        msl = os.path.join(w, "k.metal")
        open(msl, "w").write(src)
        extra = buffer_sizes(src, sizes, os.path.join(w, "sizes"))
        cmd = [METALRUN, "--repeat", str(repeat), msl, "compute", e, *map(str, grid), *args] + [extra] * bool(extra)
    else:
        (vp, ve), (fp, fe) = files["vert"], files["frag"]
        target = os.path.join(w, "target.out")
        outs.append(target)
        extra = buffer_sizes(open(fp).read(), sizes, os.path.join(w, "sizes"))
        cmd = [METALRUN, "--repeat", str(repeat), fp, "render", f"{ve}@{vp}", fe, str(grid[0]), str(grid[1]), target, *args]
        cmd += [extra] * bool(extra)
    ms = float(sh(cmd).split()[0])
    return ms, outs


def compare(name, got, want):
    tol, frac = SHADERS[name][6:8]
    a, b = array.array("f", got), array.array("f", want)
    if len(a) != len(b):
        return f"{len(a)} values, not {len(b)}"
    bad = sum(1 for x, y in zip(a, b) if not abs(x - y) <= tol * max(1.0, abs(y)))
    return None if bad <= frac * len(b) else f"{bad} of {len(b)} values differ"


def output(name, outs):
    which = SHADERS[name][5]
    return open(outs[-1] if which == "target" else os.path.join(TMP, f"{name}.run", f"r{which}.out"), "rb").read()


def wall(cmds, runs):
    """Median wall ms of each column's commands (summed); the columns take turns in each round."""
    ts = {col: [] for col in cmds}
    for _ in range(runs):
        for col, cs in cmds.items():
            t = 0.0
            for cmd in cs:
                if cmd[0] == "touch":  # not timed: makes cargo rebuild the shader crate
                    os.utime(cmd[1])
                    continue
                s = time.perf_counter()
                sh(cmd)
                t += (time.perf_counter() - s) * 1000
            ts[col].append(t)
    return {col: statistics.median(v) for col, v in ts.items()}


def source_files(name):
    st = list(SHADERS[name][1])
    return {"fledge": [f"{SRC}/{name}.fdg"], "msl": [f"{SRC}/{name}.metal"], "wgsl": [f"{SRC}/{name}.wgsl"],
            "glsl": [f"{SRC}/{name}.{s}" for s in st], "hlsl": [f"{SRC}/{name}.hlsl"], "slang": [f"{SRC}/{name}.slang"],
            "rust-gpu": [f"{SRC}/{name}.rs"]}


METALRUN = os.path.join(TMP, "metalrun")
sh(["clang", "-fobjc-arc", "-O2", os.path.join(HERE, "..", "..", "tests", "shaders", "host", "metalrun.m"),
    "-framework", "Metal", "-framework", "Foundation", "-o", METALRUN])
gpu, compile_ms, msl_size, spv_size, toks, nlines = [], [], [], [], [], []
for name in SHADERS:
    vs, spv = versions(name)
    # the columns take turns in each run, so that a change of the GPU's clock or of the load hits all of them
    order = ["msl"] + [c for c in COLS if c != "msl"]
    ms, ref = {col: [] for col in order}, None
    for r in range(RUNS):
        for col in order:
            t, outs = run(name, vs[col], REPEAT, col)
            ms[col].append(t)
            if r:
                continue
            got = output(name, outs)
            if col == "msl":
                ref = got
            else:
                bad = compare(name, got, ref)
                if bad:
                    sys.exit(f"{name}, {col}: the output differs from MSL's: {bad}")
    times = {col: STAT(ms[col]) for col in order}
    gpu.append((name, times))
    w = os.path.join(TMP, name)
    st = SHADERS[name][1]
    cmds = {"fledge": [[FLEDGE, "shader", f"{SRC}/{name}.fdg", "--target", "msl", "-o", w + ".x.metal"]],
            "fledge via SPIR-V": [[FLEDGE, "shader", f"{SRC}/{name}.fdg", "--target", "spirv", "-o", w + ".x.spv"]],
            "msl": [["xcrun", "-sdk", "macosx", "metal", "-c", f"{SRC}/{name}.metal", "-o", w + ".air"]],
            "wgsl": [["naga", f"{SRC}/{name}.wgsl", w + ".y.spv"]],
            "glsl": [["glslangValidator", "-V", f"{SRC}/{name}.{s}", "-o", w + ".y.spv"] for s in st],
            "hlsl": [["glslangValidator", "-D", "-V", "-S", s, "-e", e, f"{SRC}/{name}.hlsl", "-o", w + ".y.spv"] for s, e in st.items()],
            "slang": [[SLANGC, f"{SRC}/{name}.slang", "-target", "metal", "-line-directive-mode", "none", "-o", w + ".z.metal"]],
            "slang via SPIR-V": [[SLANGC, f"{SRC}/{name}.slang", "-target", "spirv", "-fvk-use-entrypoint-name", "-o", w + ".z.spv"]],
            "rust-gpu": [["touch", f"{SRC}/{name}.rs"], rustgpu_cmd(name, w + ".z.spv")]}
    c = wall(cmds, 10)
    compile_ms.append((name, c))
    msl_size.append((name, {col: sum(os.path.getsize(p) for p in {p for p, _ in vs[col].values()}) / 1024 for col in COLS}))
    spv_size.append((name, {("fledge via SPIR-V" if k == "fledge" else k): v / 1024 for k, v in spv.items()}))
    files = source_files(name)
    counts = json.loads(sh(["node", os.path.join(HERE, "tokens.cjs"), *[f for fs in files.values() for f in fs]]))
    toks.append((name, {col: sum(counts[f] for f in fs) for col, fs in files.items()}))
    nlines.append((name, {col: sum(lines(f) for f in fs) for col, fs in files.items()}))
    print(f"{name}: done", file=sys.stderr, flush=True)

src_cols = ["fledge", "msl", "wgsl", "glsl", "hlsl", "slang", "rust-gpu"]
print(f"\n## shaders\n\n{machine()}; GPU time: {STAT_NAME} of {RUNS} runs of the median of {REPEAT} dispatches.")
table("shaders: GPU time, ms", gpu, COLS, chart="shaders-gpu-time", unit=" ms")
table("shaders: compile time, ms", compile_ms, COLS, "{:.1f}", chart="shaders-compile-time", unit=" ms")
table("shaders: source, tokens (o200k_base)", toks, src_cols, "{:.0f}", chart="shaders-tokens")
table("shaders: source, lines", nlines, src_cols, "{:.0f}", chart="shaders-lines")
table("shaders: MSL given to Metal, KB", msl_size, COLS, "{:.1f}", chart="shaders-msl-size", unit=" KB")
table("shaders: SPIR-V, KB", spv_size, ["fledge via SPIR-V", "wgsl", "glsl", "hlsl", "slang", "rust-gpu"], "{:.1f}", chart="shaders-spirv-size", unit=" KB")
shutil.rmtree(TMP, ignore_errors=True)
