#!/usr/bin/env python3
"""Every word that a target keeps for itself (words.txt) as a name in Fledge: each validator must take the output.

Usage: words.py FLEDGE DIR TARGET...   where a target is msl, wgsl, hlsl, glsl or spirv, whose validator is installed.
One program has all words as functions, parameters, locals and fields, a second one as structs; if one fails,
halves of it are tried, so the message names the words.
"""
import os
import re
import subprocess
import sys

fledge, out = sys.argv[1:3]
here = os.path.dirname(os.path.abspath(__file__))
words = set()
for line in open(os.path.join(here, "words.txt")):
    if not line.startswith("#"):
        words |= set(re.sub(r"^[A-Z]+:", "", line).split())
# the types of HLSL: float2, int3x4, ...
for t in "bool int uint dword half float double min10float min16float min12int min16int min16uint int16_t uint16_t float16_t int64_t uint64_t".split():
    words |= {f"{t}{a}" for a in range(1, 5)} | {f"{t}{a}x{b}" for a in range(1, 5) for b in range(1, 5)}
words = sorted(words)
# types of Fledge: no struct can have these names
own = set("bool int float long u64 f16 f32 f64 i32 i64 double ptr short uint ushort u32 str sampler texture2d texture3d ulong acceleration_structure depth2d depth2d_array texture2d_array texturecube".split()) | {f"{t}{n}" for t in ("vec", "ivec", "uvec", "bvec", "mat", "half") for n in (2, 3, 4)}


def names(ws):
    s = "".join(f"struct s_{i} {{\n\t{w}: float\n}}\n\n" for i, w in enumerate(ws))
    for i, w in enumerate(ws):
        # the parameter and the local are the next word: a local may not hide the function that it is in
        v = words[(words.index(w) + 1) % len(words)]
        s += f"fn {w}({v}: float) -> float {{\n\tvar {v}{v} = {v}*2.0\n\tlet {w} = s_{i} {{ {w}: {v}{v} }}\n\treturn {w}.{w}\n}}\n\n"
    return s + entry("".join(f"\tout[{i}] = {w}({i}.0)\n" for i, w in enumerate(ws)))


def structs(ws):
    s = "".join(f"struct {w} {{\n\tx: float\n}}\n\n" for w in ws)
    return s + entry("".join(f"\tlet v{i} = {w} {{ x: {i}.0 }}\n\tout[{i}] = v{i}.x\n" for i, w in enumerate(ws)))


def entry(body):
    return f"@compute(1)\nfn all_words(@builtin(global_invocation_id) id: uvec3, out: [float]) {{\n{body}}}\n"


CHECK = {
    "msl": ["xcrun", "metal", "-c", "O.metal", "-o", "O.air"],
    "wgsl": ["naga", "O.wgsl"],
    "spirv": ["spirv-val", "O.spirv"],
    "hlsl": ["glslangValidator", "-D", "-V", "-S", "comp", "-e", "all_words", "O.hlsl", "-o", "O.spv"],
    "glsl": ["glslangValidator", "O.comp"],
}


def find(ws, f, target):
    """The words of ws that make the program wrong on their own."""
    if not ws or not error(f(ws), target):
        return []
    if len(ws) == 1:
        return ws
    return find(ws[: len(ws) // 2], f, target) + find(ws[len(ws) // 2 :], f, target)


def error(text, target):
    o = os.path.join(out, "words")
    open(o + ".fdg", "w").write(text)
    cmd = [c.replace("O", o, 1) if c.startswith("O.") else c for c in CHECK[target]]
    to = o + {"msl": ".metal", "glsl": ".comp"}.get(target, "." + target)
    for c in [[fledge, "shader", o + ".fdg", "--target", target, "-o", to] + (["--entry", "all_words"] if target == "glsl" else []), cmd]:
        r = subprocess.run(c, capture_output=True, text=True)
        if r.returncode:
            return (r.stdout + r.stderr)[:300]
    return ""


bad = 0
for target in sys.argv[3:]:
    for what, f in [("a function, parameter, local or field", names), ("a struct", structs)]:
        ws = [w for w in words if f is names or w not in own]
        e = error(f(ws), target)
        if not e:
            continue
        one = find(ws, f, target)
        print(f"FAIL {target}: not a valid name of {what}: {' '.join(one) or 'all together: ' + e}")
        bad = 1
if not bad:
    print(f"words: {len(words)} names, {' '.join(sys.argv[3:])}")
sys.exit(bad)
