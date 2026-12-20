#!/bin/bash
# Keep the entire batch in one isolated benchmark slot.
set -eu
cd "$(dirname "$0")/../../../.."
d="${CARGO_TARGET_DIR:-target}"
root=$(cd "$d/metal/player" && pwd -P)
app="$root/Output/Bench.app/Contents"
player="$app/MacOS/$(/usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$app/Info.plist")"
test -x "$player" || { echo "Build the benchmark player first"; exit 1; }
export BENCH_DIR=$(mktemp -d "$root/results.XXXXXXXX")
echo "Results $BENCH_DIR"
for ((i=0; i<${1:-12}; ++i)); do
    export BENCH_ROUND=$i
    log="$BENCH_DIR/$i.log"
    trace=()
    if [ "${BENCH_TRACE:-1}" = 1 ]; then trace=(-profiler-enable -profiler-log-file "$BENCH_DIR/$i.raw"); fi
    "$player" "${trace[@]}" -batchmode -force-metal -screen-fullscreen 0 -screen-width 320 -screen-height 240 -logFile "$log" > "$BENCH_DIR/$i.stdout" ||
        { tail -32 "$log"; exit 1; }
    grep -q PLAYER_BENCH_OK "$log" || { tail -32 "$log"; exit 1; }
    grep -q '^DRAW StandardUnity ' "$log"
    grep -q '^DRAW StandardFledge ' "$log"
    grep '^TICKET ' "$log"
done
