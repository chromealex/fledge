#!/bin/bash
# Keeps the fuzzers of tools/difffuzz running on at most 4 cores, at low priority:
#   3 workers of the differential program fuzzer (run.py), and one core that takes turns between the front-end
#   fuzzer (parsefuzz.py), the decoder fuzzer (decfuzz.py), the fuzzer of `fledge lsp` (lspfuzz.py), edits of
#   running programs (hotfuzz.py) and, once bench/public/tests.txt exists, the fuzzer of the public benchmark ports (public.py), half an hour each.
# Usage: tools/difffuzz/campaign.sh [HOURS=8] [OUT=findings/campaign]
# OUT lies outside of target, so that emptying a build folder never takes findings along.
# HOURS are active hours: time in which a benchmark stopped the fuzzers is added at the end.
# Then: tools/difffuzz/report.py OUT   (hours, programs and findings per target)
# Findings: OUT/diff/findings/*/ (small.fdg is the reduced program), OUT/front/findings, OUT/dec/findings,
# OUT/lsp/findings, OUT/hot/findings, OUT/public/findings.
cd "$(dirname "$0")/../.." || exit 1
hours=${1:-8}
out=${2:-findings/campaign}
mkdir -p "$out" && out=$(cd "$out" && pwd) || exit 1
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL ANTHROPIC_API_KEY OPENAI_API_KEY
# FLEDGE_JOB: a wrapper for heavy commands on a shared machine (it takes a slot)
[ -x target/release/fledge ] || $FLEDGE_JOB nice -n 10 cargo build --release -j 4 || exit 1
# a copy of the compiler, so that rebuilding during the campaign does not disturb it
cp target/release/fledge "$out/fledge" || exit 1
f=$out/fledge
# the same compiler with ASan in its C code (runtime.c, vm.c, std): the VM runs some programs under it. FLEDGE_ASAN
# names one; on macOS arm64 it is built here. --target keeps the flags from proc macros.
if [ -z "$FLEDGE_ASAN" ] && [ "$(uname -sm)" = "Darwin arm64" ]; then
    rt=$(clang -print-file-name=libclang_rt.asan_osx_dynamic.dylib)
    CFLAGS_aarch64_apple_darwin="-fsanitize=address -fno-omit-frame-pointer" \
        CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-Clink-arg=$rt -Clink-arg=-Wl,-rpath,$(dirname "$rt")" \
        $FLEDGE_JOB nice -n 10 cargo build --release -j 4 --target aarch64-apple-darwin --bin fledge --target-dir target/asan > "$out/asan-build.log" 2>&1 &&
        cp target/asan/aarch64-apple-darwin/release/fledge "$out/fledge-asan" && FLEDGE_ASAN=$out/fledge-asan
fi
# a fuzzer that fails, or a worker without progress for 30 minutes (FUZZ_STALL seconds; no benchmark meanwhile), is an alarm: a line in
# OUT/alarms, and exit code 1 at the end
alarm() { echo "ALARM $(date '+%d %b %H:%M'): $*" | tee -a "$out/alarms" >&2; }
began=$(date +%s)
end=$(($(date +%s) + $(python3 -c "print(int($hours * 3600))")))
nice -n 10 python3 tools/difffuzz/run.py --jobs 3 --active --hours "$hours" --seed "$(date +%s)000" --out "$out/diff" --fledge "$f" ${FLEDGE_ASAN:+--asan-fledge "$FLEDGE_ASAN"} >> "$out/diff.log" 2>&1 &
diff=$!
# a benchmark of shared job slots runs alone: quiet.py stops the fuzzers while it runs, and they go on after it.
# OUT/pauses.jsonl: when, and the CPU time that they used meanwhile
python3 tools/difffuzz/quiet.py --root $$ --log "$out/pauses.jsonl" >> "$out/quiet.log" 2>&1 &
quiet=$!
tree() { local p; for p in $(pgrep -P "$1"); do echo "$p"; tree "$p"; done; }
(
    ran=0
    last=$(date +%s)
    while kill -0 $$ 2>/dev/null; do
        sleep 5
        # a longer step than that: this was stopped for a benchmark, or the machine slept
        now=$(date +%s); [ $((now - last)) -lt 20 ] && ran=$((ran + now - last)) || ran=0; last=$now
        kill -0 $quiet 2>/dev/null || { alarm "quiet.py ended: benchmarks do not stop the fuzzers any more, see quiet.log"; exit; }
        if [ $ran -ge ${FUZZ_STALL:-1800} ]; then
            ran=0
            late=$(python3 -c "
import json, time
last = {}
for l in open('$out/diff/stats.jsonl'):
    s = json.loads(l)
    last[s['worker']] = s['now']
print(*[k for k in range(3) if time.time() - last.get(k, 0) > ${FUZZ_STALL:-1800}])" 2>&1)
            [ -n "$late" ] && kill -0 $diff 2>/dev/null && alarm "workers of run.py without progress: $late"
        fi
    done
) &
pause=$!
end_all() {
    kill $pause $quiet 2>/dev/null; wait $quiet 2>/dev/null
    local all; all=$(tree $$)
    kill -CONT $all 2>/dev/null; kill $all 2>/dev/null
    exit 0
}
trap end_all INT TERM
turn=0
# in the background with `wait`: bash ends at once when it is asked to, not after the half hour
paused() { python3 -c "
import json, os
f = '$out/pauses.jsonl'
print(int(sum(json.loads(l)['seconds'] for l in open(f) if json.loads(l)['began'] > $began) if os.path.exists(f) else 0))"; }
while left=$((end + $(paused) - $(date +%s))); [ "$left" -gt 0 ]; do
    h=$(python3 -c "print(min(0.5, $left / 3600))")
    kinds=4; [ -f bench/public/tests.txt ] && kinds=5
    if [ $((turn % kinds)) = 4 ]; then
        nice -n 10 python3 tools/difffuzz/public.py --active --hours "$h" --seed "$(date +%s)" --out "$out/public" --fledge "$f" >> "$out/public.log" 2>&1 & wait $! || alarm "public failed with exit code $?: see public.log"
    elif [ $((turn % kinds)) = 3 ]; then
        nice -n 10 python3 tools/difffuzz/hotfuzz.py --active --hours "$h" --seed "$(date +%s)" --out "$out/hot" --fledge "$f" >> "$out/hot.log" 2>&1 & wait $! || alarm "hot failed with exit code $?: see hot.log"
    elif [ $((turn % kinds)) = 2 ]; then
        nice -n 10 python3 tools/difffuzz/lspfuzz.py --active --hours "$h" --seed "$(date +%s)" --out "$out/lsp" --fledge "$f" >> "$out/lsp.log" 2>&1 & wait $! || alarm "lsp failed with exit code $?: see lsp.log"
    elif [ $((turn % kinds)) = 0 ]; then
        nice -n 10 python3 tools/difffuzz/parsefuzz.py --active --hours "$h" --seed "$(date +%s)" --out "$out/front" --fledge "$f" >> "$out/front.log" 2>&1 & wait $! || alarm "front failed with exit code $?: see front.log"
    else
        nice -n 10 python3 tools/difffuzz/decfuzz.py --active --hours "$h" --seed "$(date +%s)" --out "$out/dec" --fledge "$f" >> "$out/dec.log" 2>&1 & wait $! || alarm "dec failed with exit code $?: see dec.log"
    fi
    turn=$((turn + 1))
done
wait $diff || alarm "run.py failed with exit code $?: see diff.log"
kill $pause $quiet 2>/dev/null
[ ! -s "$out/alarms" ]
