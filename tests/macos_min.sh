#!/bin/bash
# The oldest macOS of the fledge binary is the documented one (tools/macos_min.sh; release.yml checks the binaries of
# both architectures), and programs take MACOSX_DEPLOYMENT_TARGET, as spec/tools.md says.
# Usage: tests/macos_min.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
[ "$(uname -s)" = Darwin ] || { echo "SKIP tests/macos_min.sh: macOS only"; exit 0; }
fledge=$(realpath "${1:-target/release/fledge}"); bad=0
fail() { echo "FAIL $*"; bad=1; }
out=$(bash tools/macos_min.sh "$fledge" 2>&1) || fail "$out"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
printf 'int main(void) { return 0; }\n' > "$tmp/new.c"
clang -mmacosx-version-min=13.0 "$tmp/new.c" -o "$tmp/new" && bash tools/macos_min.sh "$tmp/new" > /dev/null 2>&1 && fail "a binary for macOS 13 was accepted"
printf 'fn main() {\n\tprint("ok")\n}\n' > "$tmp/h.fdg"
for k in "" --release; do
    # shellcheck disable=SC2086
    MACOSX_DEPLOYMENT_TARGET=11.0 "$fledge" build $k "$tmp/h.fdg" -o "$tmp/h" > "$tmp/log" 2>&1 || fail "build $k: $(cat "$tmp/log")"
    [ "$("$tmp/h")" = ok ] || fail "build $k: wrong output"
    bash tools/macos_min.sh "$tmp/h" > "$tmp/log" 2>&1 || fail "fledge build $k with MACOSX_DEPLOYMENT_TARGET=11.0: $(cat "$tmp/log")"
done
# the object cache keeps the versions apart
export FLEDGE_CACHE=$tmp/cache
env -u MACOSX_DEPLOYMENT_TARGET "$fledge" build --release "$tmp/h.fdg" -o "$tmp/h" > /dev/null
n=$(find "$tmp/cache" -name '*.o' | wc -l)
MACOSX_DEPLOYMENT_TARGET=11.0 "$fledge" build --release "$tmp/h.fdg" -o "$tmp/h" > /dev/null
[ "$(find "$tmp/cache" -name '*.o' | wc -l)" -gt "$n" ] || fail "objects for another macOS version were taken from the cache"
[ $bad = 0 ] && echo "macos_min ok"
exit $bad
