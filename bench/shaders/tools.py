"""Where Slang and rust-gpu live for the shader benchmarks, and how a rust-gpu shader crate is built.

Slang: the official release slang-2026.24.1-macos-aarch64.tar.gz (sha256 checked against the release's digest), unpacked
into $SLANG_DIR (default $SHADER_TOOLS/slang). rust-gpu: spirv-builder 0.11.0 (crates.io, tag
v0.11.0 of github.com/Rust-GPU/rust-gpu) with the nightly it pins, nightly-2026-08-15, in $RUSTUP_HOME / $CARGO_HOME
(default in $SHADER_TOOLS, which is ~/.cache/fledge-shader-tools when not set); rust-gpu/builder is built once, then `builder CRATE OUT.spv`
compiles one shader crate (rust-gpu/shaders/NAME, source src/NAME.rs).
"""
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.environ.get("SHADER_TOOLS", os.path.expanduser("~/.cache/fledge-shader-tools"))
SLANGC = os.path.join(os.environ.get("SLANG_DIR", os.path.join(TOOLS, "slang")), "bin", "slangc")
NIGHTLY = "nightly-2026-08-15"
RUSTUP_HOME = os.environ.get("RUSTGPU_RUSTUP_HOME", os.path.join(TOOLS, "rustup"))
CARGO_HOME = os.environ.get("RUSTGPU_CARGO_HOME", os.path.join(TOOLS, "cargo"))
TARGET = os.environ.get("RUSTGPU_TARGET", os.path.join(HERE, "..", "..", "target", "rustgpu"))
RUSTGPU = os.path.join(HERE, "rust-gpu")
BUILDER = os.path.join(TARGET + "-builder", "release", "builder")


def env():
    e = dict(os.environ, RUSTUP_HOME=RUSTUP_HOME, CARGO_HOME=CARGO_HOME)
    e["PATH"] = os.path.join(RUSTUP_HOME, "toolchains", f"{NIGHTLY}-aarch64-apple-darwin", "bin") + ":" + e["PATH"]
    return e


def builder():
    """Builds rust-gpu/builder (spirv-builder and the rustc_codegen_spirv backend) once."""
    if not os.path.exists(BUILDER):
        r = subprocess.run(["cargo", "build", "--release", "--target-dir", TARGET + "-builder"],
                           cwd=os.path.join(RUSTGPU, "builder"), env=env())
        if r.returncode:
            sys.exit("rust-gpu builder: cargo build failed")
    return BUILDER


def rustgpu_cmd(name, out, crates=None):
    """The command that compiles shader crate NAME to the SPIR-V file OUT."""
    e = env()
    return ["env", f"RUSTUP_HOME={e['RUSTUP_HOME']}", f"CARGO_HOME={e['CARGO_HOME']}", f"PATH={e['PATH']}",
            builder(), os.path.join(crates or os.path.join(RUSTGPU, "shaders"), name), out, os.path.join(TARGET, "shaders")]


def rustgpu_build(name, out, crates=None):
    r = subprocess.run(rustgpu_cmd(name, out, crates), capture_output=True, text=True, env=env())
    if r.returncode:
        sys.exit(f"rust-gpu {name}: {r.stdout}{r.stderr}")
    return out


# Slang lays out a ConstantBuffer for Metal by Metal's rules (a float3 takes 16 bytes), where SPIR-V and the inputs of
# the benchmarks use std140/std430 (a float after a float3 fills its last 4 bytes). A Slang host fills its buffers by
# Slang's reflection; so do the benchmarks: they move each field from its SPIR-V offset to its Metal offset.

def _leaves(t, base, out):
    k = t["kind"]
    if k == "struct":
        for f in t["fields"]:
            _leaves(f["type"], base + f["binding"]["offset"], out)
    elif k == "array":
        stride = t["uniformStride"]
        for i in range(t["elementCount"]):
            _leaves(t["elementType"], base + i * stride, out)
    elif k == "vector":
        out.append((base, 4 * t["elementCount"]))
    elif k == "matrix":
        out.append((base, t["sizes"][0]["value"] if "sizes" in t else 4 * t["rowCount"] * t["columnCount"]))
    else:
        out.append((base, 4))
    return out


def _size(t):
    return next((s["value"] for s in t.get("sizes", []) if s["kind"] == "uniform"), None)


def slang_layouts(src, target, extra=()):
    """{parameter name: (binding index, element stride or None, [(offset, bytes)])} of the buffers of a Slang file."""
    import json
    import tempfile
    tmp = tempfile.mkdtemp()
    out = os.path.join(tmp, "r.json")
    r = subprocess.run([SLANGC, src, "-target", target, "-o", os.path.join(tmp, "x"), "-reflection-json", out, *extra],
                       capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"slangc reflection of {src}: {r.stderr}")
    d = json.load(open(out))
    shutil.rmtree(tmp, ignore_errors=True)
    res = {}
    for p in d["parameters"]:
        t = p["type"]
        if t["kind"] == "constantBuffer":
            res[p["name"]] = (p["binding"].get("index"), None, _leaves(t["elementType"], 0, []))
        elif t["kind"] == "resource" and t.get("baseShape") == "structuredBuffer":
            e = t["resultType"]
            res[p["name"]] = (p["binding"].get("index"), _size(e), _leaves(e, 0, []))
    return res


def slang_repack(data, src, dst):
    """The bytes of a buffer laid out by `src` (SPIR-V's layout) moved to `dst` (Metal's), both from slang_layouts."""
    (_, s_stride, s_leaves), (_, d_stride, d_leaves) = src, dst
    if s_leaves == d_leaves and s_stride == d_stride:
        return data
    n = len(data) // s_stride if s_stride else 1
    d_size = d_stride or max(o + b for o, b in d_leaves)
    out = bytearray(n * d_size)
    for i in range(n):
        for (so, b), (do, _) in zip(s_leaves, d_leaves):
            a = i * (s_stride or 0) + so
            out[i * d_size + do:i * d_size + do + b] = data[a:a + b]
    if not s_stride:
        # what lies after the struct (arrays sized by the input) keeps its place
        end = max(o + b for o, b in s_leaves)
        out += data[end:]
    return bytes(out)


def buffer_sizes(msl, sizes, path):
    """SPIRV-Cross reads the length of a runtime array (rust-gpu checks indices against it) from a buffer of sizes,
    spvBufferSizeConstants: the host gives it, one uint32 per buffer index. Returns metalrun's argument for it, or
    None if the MSL has none. sizes: {buffer index: bytes}."""
    import re
    import struct
    m = re.search(r"spvBufferSizeConstants \[\[buffer\((\d+)\)\]\]", msl)
    if not m:
        return None
    n = int(m.group(1))
    open(path, "wb").write(struct.pack(f"<{n}I", *(sizes.get(i, 0) for i in range(n))))
    return f"buf@{n}:{path}"
