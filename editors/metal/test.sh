#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
d="${CARGO_TARGET_DIR:-target}"
out="$d/metal"
xcrun clang -O2 -Wall -Wextra -fobjc-arc editors/metal/smoke.m -framework Foundation \
    -framework Metal -L"$out" -lFledgeMetal -Wl,-rpath,@executable_path -o "$out/smoke"
if [ "${1:-}" = --bench ]; then
    temp=$(mktemp -d)
    trap 'rm -f "$temp/scale.fdg"; rmdir "$temp"' EXIT
    "$out/smoke" "$d/release/fledge" "$temp/scale.fdg"
else
    "$out/smoke"
fi
