"""Where Slang and rust-gpu live for the shader benchmarks, and how a rust-gpu shader crate is built.

Slang: the official release slang-2026.24.1-macos-aarch64.tar.gz (sha256 checked against the release's digest), unpacked
into $SLANG_DIR (default /Volumes/KINGSTON/fledge-build/tools/slang). rust-gpu: spirv-builder 0.11.0 (crates.io, tag
v0.11.0 of github.com/Rust-GPU/rust-gpu) with the nightly it pins, nightly-2026-08-15, in $RUSTUP_HOME / $CARGO_HOME
(default under /Volumes/KINGSTON/fledge-build/tools); rust-gpu/builder is built once, then `builder CRATE OUT.spv`
compiles one shader crate (rust-gpu/shaders/NAME, source src/NAME.rs).
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.environ.get("SHADER_TOOLS", "/Volumes/KINGSTON/fledge-build/tools")
SLANGC = os.path.join(os.environ.get("SLANG_DIR", os.path.join(TOOLS, "slang")), "bin", "slangc")
NIGHTLY = "nightly-2026-08-15"
RUSTUP_HOME = os.environ.get("RUSTGPU_RUSTUP_HOME", os.path.join(TOOLS, "rustup"))
CARGO_HOME = os.environ.get("RUSTGPU_CARGO_HOME", os.path.join(TOOLS, "cargo"))
TARGET = os.environ.get("RUSTGPU_TARGET", "/Volumes/KINGSTON/fledge-build/shaders-slang/rustgpu")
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
