#!/bin/bash
# Builds the playground (tools/play) for wasm32: OUT/fledge-play.wasm. Needs the Rust target wasm32-wasip1
# (rustup target add wasm32-wasip1) and wasi-sdk (WASI_SDK_PATH, spec/wasm.md).
# Usage: tools/play/build.sh OUT_DIR
set -eo pipefail
cd "$(dirname "$0")"
out=${1:?usage: tools/play/build.sh OUT_DIR}
mkdir -p "$out"
out=$(cd "$out" && pwd)
: "${WASI_SDK_PATH:?set WASI_SDK_PATH to the folder of wasi-sdk}"
export WASI_SDK_PATH
# 8 MB of stack below the data, as native builds have, so that deep recursion works and an overflow traps
export CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS="-C link-arg=-zstack-size=8388608 -C link-arg=--stack-first -C link-arg=--fatal-warnings"
# fatal warnings: a C function declared with another type in Rust links, and then traps when it is called
cargo build --release --target wasm32-wasip1 --locked 2>&1 | { grep -v "^ *Compiling" || true; } >&2
target=${CARGO_TARGET_DIR:-target}
cp "$target/wasm32-wasip1/release/fledge-play.wasm" "$out/fledge-play.wasm"
