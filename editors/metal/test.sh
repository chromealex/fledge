#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
d="${CARGO_TARGET_DIR:-target}"
out="$d/metal"
build_test() {
    xcrun clang -O2 -Wall -Wextra -fobjc-arc "editors/metal/$1.m" -framework Foundation \
    -framework Metal -L"$out" -lFledgeMetal -Wl,-rpath,@executable_path -o "$out/$1"
}
if [ "${1:-}" = --preload-bench ]; then
    build_test preload_bench
    exec "$out/preload_bench"
fi
build_test smoke
if [ "${1:-}" = --bench ]; then
    temp=$(mktemp -d)
    trap 'rm -f "$temp/scale.fdg"; rmdir "$temp"' EXIT
    "$out/smoke" "$d/release/fledge" "$temp/scale.fdg"
else
    "$out/smoke"
    for test in archive_test async_test; do
        build_test "$test"
        "$out/$test"
    done
fi
