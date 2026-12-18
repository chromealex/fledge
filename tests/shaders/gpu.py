#!/usr/bin/env python3
"""Runs the shaders of NAME.fdg on the GPU through Metal and compares with `fledge run NAME.fdg` on the CPU.

Usage: gpu.py FLEDGE METALRUN NAME.fdg WORKDIR

NAME.gpu says what to run, one item per line, resources in parameter order:
  compute ENTRY GX GY GZ          or   render VS FS W H
  buf NAME i32|u32|f32 VALUES     VALUES: numbers (i32:5 for another type), `zeros N`, or `py EXPR` (a list; x, y, i are free names)
  tex NAME W H VALUES             rgba32float, 4 values per pixel, row by row
  cube NAME SIZE LEVELS VALUES    rgba32float cube: for each level the faces +x, -x, +y, -y, +z, -z, row by row
  img NAME W H                    a writable rgba32float image
  smp linear|nearest[:repeat]
  compare NAME [tol=T] [frac=F]   NAME: a buf, an img, or `target` (the image a render makes); the CPU run
                                  prints the same floats, one per line. F: share of values that may differ.
"""
import math, os, struct, subprocess, sys

fledge, metalrun, src, work = sys.argv[1:5]
name = os.path.splitext(os.path.basename(src))[0]
spec = os.path.splitext(src)[0] + ".gpu"
metal = os.path.join(work, name + ".metal")
r = subprocess.run([fledge, "shader", src, "--target", "msl", "-o", metal], capture_output=True, text=True)
if r.returncode:
    sys.exit(f"{name}: fledge shader: {r.stdout}{r.stderr}")


def values(words):
    if words[0] == "zeros":
        return [0.0] * int(words[1])
    if words[0] == "py":
        return list(eval(" ".join(words[1:]), {"math": math}))
    return [w if ":" in w else float(w) for w in words]


run, res, compare, outs = None, [], None, {}
for line in open(spec):
    w = line.split()
    if not w or w[0].startswith("#"):
        continue
    if w[0] in ("compute", "render"):
        run = w
    elif w[0] == "buf":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        fmt = {"i32": "i", "u32": "I", "f32": "f"}[w[2]]
        data = b""
        # a value may give its own type: i32:200
        for v in values(w[3:]):
            f = fmt
            if isinstance(v, str):
                t, v = v.split(":")
                f = {"i32": "i", "u32": "I", "f32": "f"}[t]
            data += struct.pack("<" + f, float(v) if f == "f" else int(float(v)))
        open(path, "wb").write(data)
        res.append("buf:" + path)
        outs[w[1]] = (path + ".out", fmt)
    elif w[0] == "tex":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[4:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"tex:{w[2]}:{w[3]}:{path}")
    elif w[0] == "cube":
        path = os.path.join(work, f"{name}.{w[1]}.bin")
        vs = values(w[4:])
        open(path, "wb").write(struct.pack(f"<{len(vs)}f", *vs))
        res.append(f"cube:{w[2]}:{w[3]}:{path}")
    elif w[0] == "img":
        path = os.path.join(work, f"{name}.{w[1]}.out")
        res.append(f"img:{w[2]}:{w[3]}:{path}")
        outs[w[1]] = (path, "f")
    elif w[0] == "smp":
        res.append("smp:" + w[1])
    elif w[0] == "compare":
        compare = w[1:]
args = [metalrun, metal] + run
if run[0] == "render":
    target = os.path.join(work, name + ".target.out")
    args.insert(len(args), target)
    outs["target"] = (target, "f")
r = subprocess.run(args + res, capture_output=True, text=True)
if r.returncode:
    sys.exit(f"{name}: metalrun: {r.stderr}")
cpu = subprocess.run([fledge, "run", src], capture_output=True, text=True)
if cpu.returncode:
    sys.exit(f"{name}: fledge run: {cpu.stdout}{cpu.stderr}")
want = [float(x) for x in cpu.stdout.split()]
path, fmt = outs[compare[0]]
data = open(path, "rb").read()
got = struct.unpack(f"<{len(data) // 4}{fmt}", data)
opts = dict(o.split("=") for o in compare[1:])
tol, frac = float(opts.get("tol", 1e-4)), float(opts.get("frac", 0))
if len(got) != len(want):
    sys.exit(f"{name}: the GPU gave {len(got)} values, the CPU {len(want)}")
bad = [i for i, (g, c) in enumerate(zip(got, want)) if not abs(g - c) <= tol * max(1.0, abs(c))]
if len(bad) > frac * len(want):
    i = bad[0]
    sys.exit(f"{name}: {len(bad)} of {len(want)} values differ, first at {i}: GPU {got[i]}, CPU {want[i]}")
print(f"{name}: GPU and CPU agree ({len(want)} values, {len(bad)} beyond {tol})")
