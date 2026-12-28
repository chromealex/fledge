#!/usr/bin/env python3
"""Runs the shaders of NAME.fdg on the GPU through Metal and compares with `fledge run NAME.fdg` on the CPU.

Usage: gpu.py FLEDGE METALRUN NAME.fdg WORKDIR
       gpu.py FLEDGE D3D12RUN NAME.fdg WORKDIR DXC     on Windows: the HLSL, through DXC, on WARP (host/d3d12run.cpp);
                                                       compute, mesh and render samples with buf, accel, smp and
                                                       tables of tex and mip

       gpu.py FLEDGE D3DOLD NAME.fdg WORKDIR 50|30     on Windows: the HLSL of --target hlsl50 or hlsl30, on Direct3D 11 or 9
                                                       (host/d3dold.cpp); compute and render samples with buf, tex,
                                                       mip, cube, smp and vertices

       gpu.py FLEDGE VKRUN NAME.fdg WORKDIR            the SPIR-V through Vulkan (host/vkrun.c); compute samples with
                                                       uniform and storage buffers

NAME.gpu says what to run, one item per line, resources in parameter order:
  compute ENTRY GX GY GZ          or   render VS FS W H   or   mesh MS FS W H GX GY GZ
                                  render may end with instances=N (N instances of the 3 vertices) and targets=N
                                  (N render targets: compare target, target1, ...) and
                                  depth=1 (a depth buffer that keeps the nearest)
  buf NAME i32|u32|f32|f16|i64|u64 VALUES     VALUES: numbers (i32:5 for another type), `zeros N`, or `py EXPR` (a list; x, y, i are free names)
                                  @NAME is the 64-bit address of the data NAME
  vertices SIZES VALUES           the vertices of a render (D3DOLD only): floats, attribute i has as many as the i-th of
                                  the sizes 3,2,...; a sample with it has no other target than hlsl50 and hlsl30 here
  cmds NAME N                     draw_commands for N draws (Metal); `compute ... draws=VS:FS:W:H` then runs them, and
                                  `target` is the image
  data NAME TYPE VALUES           a buffer that only its address leads to
  tex NAME W H VALUES             rgba32float, 4 values per pixel, row by row
  mip NAME W H LEVELS VALUES      the same with mip levels, one after the other, each half the size
  cube NAME SIZE LEVELS VALUES    rgba32float cube: for each level the faces +x, -x, +y, -y, +z, -z, row by row
  arr NAME W H N VALUES           rgba32float texture2d_array, layer by layer
  tex3 NAME W H D VALUES          rgba32float texture3d, slice by slice
  depth NAME W H VALUES           depth32float texture, one value per pixel
  deptharr NAME W H N VALUES      depth32float texture2d_array
  table NAME N                    a table [texture2d; N]: the next N textures (tex, mip) are in it
  img NAME W H [FMT]              a writable image, rgba32float or FMT (read back as 4 floats per pixel)
  smpcmp linear|nearest           a comparison sampler (less-equal)
  accel NAME VALUES               an acceleration structure of the triangles VALUES (9 floats each); a GPU without
                                  ray tracing (metalrun exits 77) or mesh shaders skips the sample
  then ENTRY BUF                  after the compute, dispatch ENTRY with the workgroup counts in the buffer BUF
  smp linear|nearest[:repeat]
  compare NAME [tol=T] [frac=F]   NAME: a buf, an img, or `target` (the image a render makes); the CPU run
                                  prints the same floats, one per line. F: share of values that may differ.
                                  Several compare lines: the CPU prints the values of each in turn.
  virtual OLD NEW                 on the virtual GPU of an Intel macOS guest, and only there (its name is asked),
                                  both sides run the source with NEW for OLD, and a line says so
"""
import math, os, re, struct, subprocess, sys

fledge, metalrun, src, work = sys.argv[1:5]
old = sys.argv[5] if len(sys.argv) > 5 and sys.argv[5] in ("50", "30") else None
dxc = sys.argv[5] if len(sys.argv) > 5 and not old else None
name = os.path.splitext(os.path.basename(src))[0]
spec = os.path.splitext(src)[0] + ".gpu"
metal = os.path.join(work, name + (f".{old}.hlsl" if old else ".hlsl" if dxc else ".metal"))
swaps = [w[1:] for w in map(str.split, open(spec)) if w[:1] == ["virtual"]]
gpu = subprocess.run([metalrun, "--name"], capture_output=True, text=True).stdout.strip() if swaps and not dxc and not old else ""
if gpu == "Apple Paravirtual device" and os.uname().machine == "x86_64":
    text = open(src).read()
    for was, new in swaps:
        if text.count(was) != 1:
            sys.exit(f"{name}: `{was}` of the line virtual stands {text.count(was)} times in the source")
        text = text.replace(was, new)
        print(f"{name}: on {gpu} (x86-64) both sides run `{new}` for `{was}`, see {name}.gpu")
    src = os.path.join(work, name + ".virtual.fdg")
    with open(src, "w") as f:
        f.write(text)
vk = os.path.basename(metalrun).startswith("vkrun")
r = subprocess.run([fledge, "shader", src, "--target", "hlsl" + old if old else "hlsl" if dxc else "msl", "-o", metal], capture_output=True, text=True)
if r.returncode:
    sys.exit(f"{name}: fledge shader: {r.stdout}{r.stderr}")


def values(words):
    if words[0] == "zeros":
        return [0.0] * int(words[1])
    if words[0] == "py":
        return list(eval(" ".join(words[1:]), {"math": math}))
    return [w if ":" in w or w[0] == "@" else int(w) if w.lstrip("-").isdigit() else float(w) for w in words]


run, res, compares, outs, then, draw = None, [], [], {}, None, {}
data_at, addresses, verts = {}, [], None
for line in open(spec):
    w = line.split()
    if not w or w[0].startswith("#") or w[0] == "virtual":
        continue
    if w[0] in ("compute", "render", "mesh"):
        run = [x for x in w if "=" not in x]
        draw = dict(x.split("=") for x in w if "=" in x)
    elif w[0] in ("buf", "data"):
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        fmt = {"i32": "i", "u32": "I", "f32": "f", "i64": "q", "u64": "Q", "f16": "e"}[w[2]]
        data = b""
        # a value may give its own type: i32:200
        for v in values(w[3:]):
            f = fmt
            if isinstance(v, str) and v[0] == "@":
                addresses.append(f"addr:{sum(r.startswith('buf:') for r in res)}:{len(data)}:{data_at[v[1:]]}")
                data += bytes(8)
                continue
            if isinstance(v, str):
                t, v = v.split(":")
                v = int(v) if v.lstrip("-").isdigit() else float(v)
                f = {"i32": "i", "u32": "I", "f32": "f", "i64": "q", "u64": "Q", "f16": "e"}[t]
            data += struct.pack("<" + f, float(v) if f in "fe" else v if isinstance(v, int) else int(float(v)))
        open(path, "wb").write(data)
        if w[0] == "data":
            data_at[w[1]] = len(data_at)
            res.append("data:" + path)
            continue
        res.append("buf:" + path)
        outs[w[1]] = (path + ".out", fmt)
    elif w[0] == "vertices":
        if not old:
            print(f"SKIP shaders {name}: only d3dold draws vertices")
            sys.exit(0)
        path = os.path.join(work, f"{name}.vertices.bin")
        vs = values(w[2:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        verts = f"vertices={w[1]}:{path}"
    elif w[0] == "cmds":
        res.append("cmds:" + w[2])
    elif w[0] == "tex":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[4:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"tex:{w[2]}:{w[3]}:{path}")
    elif w[0] == "mip":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[5:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"mip:{w[2]}:{w[3]}:{w[4]}:{path}")
    elif w[0] == "cube":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[4:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"cube:{w[2]}:{w[3]}:{path}")
    elif w[0] in ("arr", "tex3", "depth", "deptharr"):
        dims = 3 if w[0] in ("arr", "tex3", "deptharr") else 2
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[2 + dims:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(":".join([w[0]] + w[2:2 + dims] + [path]))
    elif w[0] == "img":
        path = os.path.join(work, f"{name}.{w[1]}.out")
        res.append(f"img:{w[2]}:{w[3]}:{path}" + (f":{w[4]}" if len(w) > 4 else ""))
        outs[w[1]] = (path, "f")
    elif w[0] == "then":
        bufs = [r for r in res if r.startswith("buf:")]
        then = f"{w[1]}@{[os.path.basename(b)[len(name) + 1:-4] for b in [r[4:] for r in bufs]].index(w[2])}"
    elif w[0] == "accel":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[2:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"accel:{path}")
    elif w[0] == "table":
        res.append("table:" + w[2])
    elif w[0] == "smpcmp":
        res.append("smpcmp:" + w[1])
    elif w[0] == "smp":
        res.append("smp:" + w[1])
    elif w[0] == "compare":
        compares.append(w[1:])
res += addresses
args = [metalrun] + (["--then", then] if then else []) + (["--instances", draw["instances"]] if "instances" in draw else []) + (["--draws", draw["draws"] + ":" + os.path.join(work, f"{name}.target.out")] if "draws" in draw else []) + (["--depth"] if "depth" in draw else []) + [metal] + run
if "draws" in draw:
    outs["target"] = (os.path.join(work, f"{name}.target.out"), "f")
if run[0] in ("render", "mesh"):
    names = ["target"] + [f"target{k}" for k in range(1, int(draw.get("targets", 1)))]
    targets = [os.path.join(work, f"{name}.{n}.out") for n in names]
    # after W H: OUT, then the workgroups of a mesh draw
    at = len(args) - len(run) + 5
    args.insert(at, ",".join(targets))
    for n, t in zip(names, targets):
        outs[n] = (t, "f")
if vk:
    if run[0] != "compute" or then or any(x.split(":")[0] not in ("buf", "data", "addr") for x in res):
        sys.exit(0)
    msl = open(metal).read()
    size = re.search(r"// workgroup size (\d+) (\d+) (\d+)\nkernel void %s\(" % run[1], msl).groups()
    spv = os.path.join(work, f"{name}.{run[1]}.vk.spv")
    s = subprocess.run([fledge, "shader", src, "--target", "spirv", "--entry", run[1], "-o", spv], capture_output=True, text=True)
    if s.returncode:
        sys.exit(f"{name}: fledge shader: {s.stdout}{s.stderr}")
    args = [metalrun, spv, run[1]] + [str(-(-int(g) // int(w))) for g, w in zip(run[2:5], size)]
if dxc:
    # registers: a resource that is not in a table has the binding of its place among those (the class comes from the
    # HLSL; a sampler is a place in naga's heap of samplers); the textures of tables are t0, t1, ... of space1
    hlsl = open(metal).read()
    entries = run[1:3] if run[0] in ("mesh", "render") else run[1:2]
    names = "(?:%s)" % "|".join(entries)
    kinds = {"t": "srv", "u": "uav", "b": "cbv"}
    out, binding, in_table, table_reg = [], 0, 0, 0
    for x in res:
        kind, path = x.split(":", 1)
        if kind == "table":
            in_table = int(path)
            continue
        if in_table:
            if kind not in ("tex", "mip"):
                sys.exit(f"{name}: a table on D3D12 holds tex and mip only, not {kind}")
            # the path of the file may have a colon in it (C:\...)
            w, h, levels, file = path.split(":", 3) if kind == "mip" else path.split(":", 2)[:2] + ["1", path.split(":", 2)[2]]
            out.append(f"tabletex@{table_reg}:{w}:{h}:{levels}:{file}")
            in_table, table_reg = in_table - 1, table_reg + 1
            continue
        k, binding = binding, binding + 1
        if kind == "smp":
            out.append(f"smp@{k}:{path}")
            continue
        if kind in ("smpcmp", "tex", "mip", "cube", "arr", "tex3", "depth", "deptharr", "img"):
            sys.exit(f"{name}: d3d12run has no {kind} outside a table")
        reg = re.search(r"%s_\w+ : register\(([tub])%d\)" % (names, k), hlsl)
        if not reg:
            sys.exit(f"{name}: no register {k} in the HLSL")
        out.append(f"{'accel' if kind == 'accel' else kinds[reg[1]]}@{k}:{path}")
    res = out
    dxil = []
    for e in entries:
        # the HLSL says how to compile each entry point
        how = re.search(r"^// %s: dxc (.*)$" % e, hlsl, re.M)[1].split()
        dxil.append(os.path.join(work, f"{name}.{e}.dxil"))
        r = subprocess.run([dxc, "-nologo", *how, "-Fo", dxil[-1], metal], capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"{name}: dxc {e}: {r.stdout}{r.stderr}")
    if run[0] == "mesh":
        args = [metalrun, "mesh"] + dxil + run[3:5] + [outs["target"][0]] + run[5:]
    elif run[0] == "render":
        if "targets" in draw or "depth" in draw:
            sys.exit(f"{name}: d3d12run draws into one target without depth")
        args = [metalrun, "render"] + dxil + run[3:5] + [outs["target"][0], draw.get("instances", "1")]
    else:
        wg = re.search(r"numthreads\((\d+), (\d+), (\d+)\)\]\s*void %s\(" % entries[0], hlsl)
        args = [metalrun, "compute"] + dxil + [str(-(-int(g) // int(w))) for g, w in zip(run[2:5], wg.groups())]
if old:
    # the registers: the first lines of the HLSL name those of each entry point, in the order of its parameters
    hlsl = open(metal).read()
    out = []
    def entry(e):
        # an entry point with the name of a word of HLSL has another one there
        return re.search(r"^// %s: fxc /T \S+ /E (\S+)" % e, hlsl, re.M)[1]
    for e in run[1:3] if run[0] == "render" else run[1:2]:
        regs = re.findall(r"^// %s: (\S+)(?: with (\S+))? is ([a-z]\d+)" % e, hlsl, re.M)
        regs = [r for r in regs if r[0] != "fledge_half_pixel"]
        if old == "30":
            # a texture and its sampler have one line there, and a sampler may serve several textures
            bufs = [[r[2]] for r in regs if not r[1]]
            texs = [[r[2]] for r in regs if r[1]]
            smps = [[r[2] for r in regs if r[1] == n] for n in dict.fromkeys(r[1] for r in regs if r[1])]
            kinds = [x.split(":")[0] for x in res]
            order = {"buf": iter(bufs), "smp": iter(smps)}
            regs = [next(order.get(k, order.setdefault("tex", iter(texs))), []) for k in kinds]
        else:
            regs = [[r[2]] for r in regs]
        pairs = [(reg, x) for some, x in zip(regs, res) for reg in some]
        for reg, x in pairs:
            kind, path = x.split(":", 1)
            if kind == "tex":
                w, h, file = path.split(":", 2)
                path = f"tex:{w}:{h}:1:{file}"
            elif kind == "mip":
                path = "tex:" + path
            elif kind in ("cube", "smp"):
                path = x
            elif kind != "buf":
                print(f"{name}: compiled, not run: d3dold has no {kind}")
                sys.exit(0)
            out.append(f"{reg}={path}")
    res = sorted(set(out)) + ([verts] if verts else [])
    if run[0] == "mesh" or then or "draws" in draw or "depth" in draw:
        print(f"{name}: compiled, not run: d3dold has compute and render without depth only")
        sys.exit(0)
    if run[0] == "compute":
        wg = re.search(r"numthreads\((\d+), (\d+), (\d+)\)\]\s*void %s\(" % entry(run[1]), hlsl)
        args = [metalrun, "compute", metal, entry(run[1])] + [str(-(-int(g) // int(w))) for g, w in zip(run[2:5], wg.groups())]
    else:
        args = [metalrun, "render11" if old == "50" else "render9", metal] + [entry(e) for e in run[1:3]] + run[3:5] + [",".join(targets), draw.get("instances", "1")]
r = subprocess.run(args + res, capture_output=True, text=True)
if dxc:
    print(f"{name}: {r.stdout.strip()}" + (" (compiled, not run)" if r.returncode == 77 else ""))
if r.returncode == 77 and dxc:
    sys.exit(0)
if r.returncode == 77 and old:
    print(f"{name}: compiled, not run: {r.stdout.strip()}")
    sys.exit(0)
if r.returncode == 77:
    print(f"SKIP shaders {name} on {'Vulkan' if vk else 'Metal'}: {r.stdout.strip().removeprefix('SKIP: ')}")
    sys.exit(0)
if r.returncode:
    sys.exit(f"{name}: {os.path.basename(metalrun)}: {r.stderr}")
cpu = subprocess.run([fledge, "run", src], capture_output=True, text=True)
if cpu.returncode:
    sys.exit(f"{name}: fledge run: {cpu.stdout}{cpu.stderr}")
want_all = cpu.stdout.split()
at = 0
for compare in compares:
    path, fmt = outs[compare[0]]
    data = open(path, "rb").read()
    got = struct.unpack(f"<{len(data) // struct.calcsize(fmt)}{fmt}", data)
    # integers exactly: 64-bit ones do not fit a float
    want = [float(x) if fmt in "fe" else int(float(x)) if "." in x or "e" in x else int(x) for x in want_all[at:at + len(got)]]
    at += len(got)
    opts = dict(o.split("=") for o in compare[1:])
    tol, frac = float(opts.get("tol", 1e-4)), float(opts.get("frac", 0))
    if len(got) != len(want):
        sys.exit(f"{name}: the GPU gave {len(got)} values of {compare[0]}, the CPU {len(want)}")
    bad = [i for i, (g, c) in enumerate(zip(got, want)) if not abs(g - c) <= tol * max(1.0, abs(c))]
    if len(bad) > frac * len(want):
        some = ", ".join(f"{i}: GPU {got[i]} CPU {want[i]}" for i in bad[:16])
        sys.exit(f"{name}: {len(bad)} of {len(want)} values of {compare[0]} differ, the first ones at {some}")
    print(f"{name}: GPU and CPU agree on {compare[0]} ({len(want)} values, {len(bad)} beyond {tol})")
if at != len(want_all):
    sys.exit(f"{name}: the CPU printed {len(want_all)} values, the GPU buffers hold {at}")
