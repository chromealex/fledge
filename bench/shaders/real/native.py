#!/usr/bin/env python3
"""Is a port the same program as its original? Both MSL sources are compiled to the machine code of an Apple GPU
(xcrun metal, then metal-tt) with the same resource numbers, and the code is compared. Nothing is run or timed.
Where they differ for a reason outside the shader's math, the original is compiled again without that reason:
  storage   its uniform block with an array as a storage buffer, as Fledge passes arrays
  naga      without what naga and SPIRV-Cross add to WGSL: loop counters, zeroed workgroup memory, ordered `!=`

  python3 real/native.py [SHADER ...]     same code, or the size of each
  ARCH=applegpu_g15d                      the GPU to compile for (`xcrun metal-arch`)
  KEEP=dir                                keep the MSL, the metallibs and the machine code
"""

import json
import os
import re
import struct
import sys

import bench

bench.ONLY_COLS = ["fledge", "original"]  # the others need tools that this comparison does without
ARCH = os.environ.get("ARCH", "applegpu_g15d")
OUT = os.environ.get("KEEP") or os.path.join(bench.TMP, "native")


def renumber(s, col, path, entry):
    """The source with the entry point's resources numbered by the port's parameters; samplers that the bench
    gives the same sampler become one, as the port has one."""
    src = open(path).read()
    # specialization constants keep their defaults, as in the bench
    src = re.sub(r"constant \w+ (\w+) \[\[function_constant\(\d+\)\]\];\n(constant \w+ \w+) = is_function_constant_defined\(\1\) \? \1 : ", r"\2 = ", src)
    m = re.search(rf"\b{entry}\((.*?)\)\s*\{{", src, re.S)
    alias = s.get("alias", {}).get(col, {})
    order = BOUND.setdefault(s["name"], {})
    params, seen, rename = [], {}, {}
    for p in re.split(r",\s*(?![^<(\[]*[>)\]])", m.group(1)):
        r = re.search(r"(\w+)\s*\[\[(buffer|texture|sampler)\((\d+)\)\]\]", p)
        if r:
            name, kind = r.group(1), r.group(2)
            to = alias.get(name, alias.get(f"{kind}:{r.group(3)}", name))
            if (kind, to) in seen:
                rename[name] = seen[kind, to]
                continue
            seen[kind, to] = name
            # what the port calls differently (one block for two buffers) comes after its own
            i = order.setdefault((kind, to), sum(k == kind for k, _ in order))
            p = p.replace(r.group(0), f"{name} [[{kind}({i})]]")
        params.append(p.strip())
    body = src[m.end():]
    for a, b in rename.items():
        body = re.sub(rf"\b{a}\b", b, body)
    return src[:m.start(1)] + ", ".join(params) + src[m.end(1):m.end()] + body


BOUND = {}


def section(data, name, at=0):
    """A section of a Mach-O file."""
    ncmds, p = struct.unpack_from("<I", data, at + 16)[0], at + 32
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, p)
        if cmd == 0x19:
            n, q = struct.unpack_from("<I", data, p + 64)[0], p + 72
            for _ in range(n):
                if data[q:q + 16].rstrip(b"\0") == name:
                    length, off = struct.unpack_from("<QI", data, q + 40)
                    return data[at + off:at + off + length]
                q += 80
        p += size
    return None


def compile_native(name, src, entry, render, formats):
    f = os.path.join(OUT, name)
    open(f + ".metal", "w").write(src)
    bench.sh(["xcrun", "metal", "-O2", "-w", f + ".metal", "-o", f + ".metallib"])
    libs = [{"label": "lib", "path": f + ".metallib"}]
    if render:
        libs.append({"label": "vs", "path": os.path.join(OUT, "fullscreen.metallib")})
        pipe = {"render_pipelines": [{"vertex_function": "alias:vs#vs", "fragment_function": f"alias:lib#{entry}",
                                      "color_attachments": [{"pixel_format": p} for p in formats]}]}
    else:
        pipe = {"compute_pipelines": [{"compute_function": f"alias:lib#{entry}"}]}
    json.dump({"pipelines": pipe, "libraries": {"paths": libs}}, open(f + ".mtlp-json", "w"))
    bench.sh(["xcrun", "metal-tt", "-arch", ARCH, "-platform_version", "macos", "15.0", "15.0", f + ".metallib", f + ".mtlp-json", "-o", f + ".gpubin"])
    inner = section(open(f + ".gpubin", "rb").read(), b"__fragment" if render else b"__compute")
    code = section(inner, b"__text")
    open(f + ".code", "wb").write(code)
    return code


def storage(src):
    return re.sub(r"constant (Lights|UBOSSAOKernel|UBO)& (?=\w+ \[\[)", r"const device \1& ", src) if re.search(r"\[(4|5|6|64)\];", src) else src


def naga(src):
    src = re.sub(r"\s*if \(all\(uint2\(0u\) == _\d+\)\)\s*\{\s*break;\s*\}\s*_\d+ -= uint2\(uint\(_\d+\.y == 0u\), 1u\);", "", src)
    src = re.sub(r"\s*if \(gl_LocalInvocationIndex == 0u\)\s*\{\s*_\d+ = _\d+;\s*\}\s*threadgroup_barrier\(mem_flags::mem_threadgroup\);", "", src)
    return re.sub(r"isordered\(\w+, \w+\) && ", "", src)


def main():
    os.makedirs(OUT, exist_ok=True)
    want = sys.argv[1:]
    fs = os.path.join(OUT, "fullscreen.metal")
    bench.sh([bench.FLEDGE, "shader", os.path.join(bench.PORTS, "fullscreen.fdg"), "--target", "msl", "-o", fs])
    bench.sh(["xcrun", "metal", "-O2", "-w", fs, "-o", fs + "lib"])
    for s in bench.SHADERS:
        if want and s["name"] not in want:
            continue
        msl, _ = bench.build(s)
        render = s["kind"] != "compute"
        formats = ["R32Float" if s.get("r32") else "RGBA32Float"] * s.get("targets", 1)
        go = lambda what, src, entry: compile_native(f"{s['name']}.{what}", src, entry, render, formats)
        port = go("fledge", renumber(s, "fledge", *msl["fledge"]), msl["fledge"][1])
        src, entry = renumber(s, "original", *msl["original"]), msl["original"][1]
        sizes = []
        for what, change in (("original", str), ("storage", storage), ("naga", naga)):
            new = change(src)
            if what == "original" or new != src:
                src, code = new, go(what, new, entry)
                sizes.append(f"{what} {len(code)}" + " (the same code)" * (code == port))
        print(f"{s['name']:12} Fledge {len(port)}, " + ", ".join(sizes), flush=True)


if __name__ == "__main__":
    main()
