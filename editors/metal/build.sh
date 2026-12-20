#!/bin/bash
# Run after cargo build --release, from the Fledge source tree.
set -eu
cd "$(dirname "$0")/../.."
d="${CARGO_TARGET_DIR:-target}"
out="$d/metal"
mkdir -p "$out"
rustc --edition 2021 -O --crate-type staticlib editors/metal/compile.rs \
    --extern fledge="$d/release/libfledge.rlib" -L "dependency=$d/release/deps" -o "$out/compiler.a"
xcrun clang -O2 -Wall -Wextra -fobjc-arc -dynamiclib editors/metal/runtime.m "$out/compiler.a" \
    -framework Foundation -framework Metal -framework Security -framework CoreFoundation -liconv -lc++ \
    -Wl,-exported_symbol,_fdg_metal_create -Wl,-exported_symbol,_fdg_metal_free \
    -Wl,-exported_symbol,_fdg_metal_prepare -Wl,-exported_symbol,_fdg_metal_run \
    -install_name @rpath/libFledgeMetal.dylib -o "$out/libFledgeMetal.dylib"
