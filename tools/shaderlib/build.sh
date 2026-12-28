#!/bin/bash
# Builds the small library with only fledge_shader of include/fledge.h: OUT/libfledge_shader.a. Needs Rust alone, also
# for another system: `rustup target add TARGET` first (spec/embedding.md, "Shaders at run time").
# FLEDGE_SHADER_TARGETS="glsl": only these of spirv, hlsl (with hlsl50 and hlsl30) and glsl (with webgl2), besides msl and
# wgsl, which are always there: a smaller library, for example for a browser.
# Usage: tools/shaderlib/build.sh OUT_DIR [TARGET, such as aarch64-apple-ios, aarch64-linux-android, wasm32-unknown-emscripten]
set -eo pipefail
out=${1:?usage: tools/shaderlib/build.sh OUT_DIR [TARGET]}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")"
args=() dir=release
[ -n "$2" ] && args=(--target "$2") dir=$2/release
# as for fledge itself (build.rs): not the version of the SDK that is installed
case "$2" in "" | *-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0} ;; esac
# a browser loads it: small before fast
case "$2" in wasm32-*) export CARGO_PROFILE_RELEASE_OPT_LEVEL=${CARGO_PROFILE_RELEASE_OPT_LEVEL:-z} ;; esac
[ -z "${FLEDGE_SHADER_TARGETS+x}" ] || args+=(--no-default-features --features "$FLEDGE_SHADER_TARGETS")
cargo build --release --locked "${args[@]}" 2>&1 | { grep -v "^ *Compiling" || true; } >&2
cp "${CARGO_TARGET_DIR:-target}/$dir/libfledge_shader.a" "$out/libfledge_shader.a"
