#!/bin/bash
# `build --release --shared-runtime` (the runtime in a library next to the program): every file of tests/ok prints
# what `fledge run` prints, and the program still runs from another folder and after the library of the cache is gone.
# Usage: tests/shared_runtime.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
[ "$(uname)" = Darwin ] || [ "$(uname)" = Linux ] || { echo "SKIP shared_runtime.sh: macOS and Linux only"; exit 0; }
export fledge T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
one() {
    f=$1; n=$(basename "$f" .fdg); d=$T/$n; mkdir -p "$d"
    python3 tools/tests_to_main.py "$f" "$d/all.fdg"
    "$fledge" run "$d/all.fdg" > "$d/run" 2>&1
    if "$fledge" build --release --shared-runtime "$d/all.fdg" -o "$d/all" > "$d/log" 2>&1; then
        "$d/all" > "$d/out" 2>&1
        cmp -s "$d/run" "$d/out" || echo "FAIL $f: output differs from run: $(diff "$d/run" "$d/out" | head -4)"
    else
        echo "FAIL $f: $(head -c 600 "$d/log")"
    fi
}
export -f one
ls tests/ok/*.fdg | xargs -P "$(sysctl -n hw.ncpu 2>/dev/null || nproc)" -I{} bash -c 'one {}' > "$T/failures"
bad=0
[ -s "$T/failures" ] && { cat "$T/failures"; bad=1; }
# the library goes next to the program, and only that copy is needed
cd "$T" || exit 1
printf 'fn main() {\n\tprint("shared")\n}\n' > s.fdg
mkdir -p a b
FLEDGE_CACHE=$T/cache "$fledge" build --release --shared-runtime s.fdg -o a/s > log 2>&1 || { echo "FAIL build: $(cat log)"; bad=1; }
ls a/libfledgert-* > /dev/null 2>&1 || { echo "FAIL no library next to the program: $(ls a)"; bad=1; }
rm -rf "$T/cache"
(cd b && ../a/s) | grep -qx shared || { echo "FAIL the program does not run from another folder"; bad=1; }
[ $bad = 0 ] && echo "shared runtime: $(ls "$OLDPWD"/tests/ok/*.fdg | wc -l | tr -d ' ') programs as with run"
exit $bad
