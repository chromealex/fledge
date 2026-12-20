#!/bin/bash
# Run after cargo build --release, from the Fledge source tree.
set -eu
cd "$(dirname "$0")/../.."
d="${CARGO_TARGET_DIR:-target}"
out="$d/metal"
mkdir -p "$out"
rustc --edition 2021 -O --crate-type staticlib editors/metal/compile.rs \
    --extern fledge="$d/release/libfledge.rlib" -L "dependency=$d/release/deps" -o "$out/compiler.a"
build_id=$(git rev-parse --verify HEAD 2>/dev/null || echo local)
xcrun clang -O2 -DFDG_BUILD_ID="\"$build_id\"" -Wall -Wextra -fobjc-arc -dynamiclib editors/metal/runtime.m editors/metal/async.m "$out/compiler.a" \
    -framework Foundation -framework Metal -framework Security -framework CoreFoundation -liconv -lc++ \
    -Wl,-exported_symbol,_fdg_metal_create -Wl,-exported_symbol,_fdg_metal_free \
    -Wl,-exported_symbol,_fdg_metal_prepare -Wl,-exported_symbol,_fdg_metal_run \
    -Wl,-exported_symbol,_fdg_metal_prepare_cached -Wl,-exported_symbol,_fdg_metal_preload \
    -Wl,-exported_symbol,_fdg_metal_poll -Wl,-exported_symbol,_fdg_metal_execute \
    -Wl,-exported_symbol,_fdg_metal_release -Wl,-exported_symbol,_fdg_metal_drain \
    -install_name @rpath/libFledgeMetal.dylib -o "$out/libFledgeMetal.dylib"
