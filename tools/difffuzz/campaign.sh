#!/bin/bash
# Keeps the fuzzers of tools/difffuzz running on at most 4 cores, at low priority:
#   3 workers of the differential program fuzzer (run.py), and one core that takes turns between the front-end
#   fuzzer (parsefuzz.py), the decoder fuzzer (decfuzz.py), the fuzzer of `fledge lsp` (lspfuzz.py) and, once
#   bench/public/tests.txt exists, the fuzzer of the public benchmark ports (public.py), half an hour each.
# Usage: tools/difffuzz/campaign.sh [HOURS=8] [OUT=target/fuzz-campaign]
# Then: tools/difffuzz/report.py OUT   (hours, programs and findings per target)
# Findings: OUT/diff/findings/*/ (small.fdg is the reduced program), OUT/front/findings, OUT/dec/findings,
# OUT/lsp/findings, OUT/public/findings.
cd "$(dirname "$0")/../.." || exit 1
hours=${1:-8}
out=${2:-target/fuzz-campaign}
mkdir -p "$out"
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL ANTHROPIC_API_KEY OPENAI_API_KEY
# FLEDGE_JOB: a wrapper for heavy commands on a shared machine (it takes a slot)
[ -x target/release/fledge ] || $FLEDGE_JOB nice -n 10 cargo build --release -j 4 || exit 1
# a copy of the compiler, so that rebuilding during the campaign does not disturb it
cp target/release/fledge "$out/fledge" || exit 1
f=$(pwd)/$out/fledge
# the same compiler with ASan in its C code (runtime.c, vm.c, std): the VM runs some programs under it. FLEDGE_ASAN
# names one; on macOS arm64 it is built here. --target keeps the flags from proc macros.
if [ -z "$FLEDGE_ASAN" ] && [ "$(uname -sm)" = "Darwin arm64" ]; then
    rt=$(clang -print-file-name=libclang_rt.asan_osx_dynamic.dylib)
    CFLAGS_aarch64_apple_darwin="-fsanitize=address -fno-omit-frame-pointer" \
        CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="-Clink-arg=$rt -Clink-arg=-Wl,-rpath,$(dirname "$rt")" \
        $FLEDGE_JOB nice -n 10 cargo build --release -j 4 --target aarch64-apple-darwin --bin fledge --target-dir target/asan > "$out/asan-build.log" 2>&1 &&
        cp target/asan/aarch64-apple-darwin/release/fledge "$out/fledge-asan" && FLEDGE_ASAN=$(pwd)/$out/fledge-asan
fi
# a fuzzer that fails, or a worker without progress for 30 minutes (FUZZ_STALL seconds; no benchmark meanwhile), is an alarm: a line in
# OUT/alarms, and exit code 1 at the end
alarm() { echo "ALARM $(date '+%d %b %H:%M'): $*" | tee -a "$out/alarms" >&2; }
end=$(($(date +%s) + $(python3 -c "print(int($hours * 3600))")))
nice -n 10 python3 tools/difffuzz/run.py --jobs 3 --hours "$hours" --seed "$(date +%s)000" --out "$out/diff" --fledge "$f" ${FLEDGE_ASAN:+--asan-fledge "$FLEDGE_ASAN"} >> "$out/diff.log" 2>&1 &
diff=$!
# a benchmark of shared job slots (a directory $JOB_ROOT/bench while it runs) runs alone: the fuzzers stop while it
# runs and go on after it
jobs_root=${JOB_ROOT:-/tmp/fledge-jobs}
tree() { local p; for p in $(pgrep -P "$1"); do echo "$p"; tree "$p"; done; }
(
    stopped=0
    ran=0
    while kill -0 $$ 2>/dev/null; do
        [ $stopped = 0 ] && ran=$((ran + 5)) || ran=0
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
        if [ -d "$jobs_root/bench" ] && [ $stopped = 0 ]; then
            kill -STOP $(tree $$ | grep -vxF -f <(echo $BASHPID; tree $BASHPID)) 2>/dev/null; stopped=1
        elif [ ! -d "$jobs_root/bench" ] && [ $stopped = 1 ]; then
            kill -CONT $(tree $$) 2>/dev/null; stopped=0
        fi
        sleep 5
    done
) &
pause=$!
trap 'kill $diff $pause 2>/dev/null; kill -CONT $(tree $$) 2>/dev/null; pkill -P $$ 2>/dev/null; exit 0' INT TERM
turn=0
while [ "$(date +%s)" -lt "$end" ]; do
    left=$(( (end - $(date +%s)) ))
    h=$(python3 -c "print(min(0.5, $left / 3600))")
    kinds=3; [ -f bench/public/tests.txt ] && kinds=4
    if [ $((turn % kinds)) = 3 ]; then
        nice -n 10 python3 tools/difffuzz/public.py --hours "$h" --seed "$(date +%s)" --out "$out/public" --fledge "$f" >> "$out/public.log" 2>&1 || alarm "public failed with exit code $?: see public.log"
    elif [ $((turn % kinds)) = 2 ]; then
        nice -n 10 python3 tools/difffuzz/lspfuzz.py --hours "$h" --seed "$(date +%s)" --out "$out/lsp" --fledge "$f" >> "$out/lsp.log" 2>&1 || alarm "lsp failed with exit code $?: see lsp.log"
    elif [ $((turn % kinds)) = 0 ]; then
        nice -n 10 python3 tools/difffuzz/parsefuzz.py --hours "$h" --seed "$(date +%s)" --out "$out/front" --fledge "$f" >> "$out/front.log" 2>&1 || alarm "front failed with exit code $?: see front.log"
    else
        nice -n 10 python3 tools/difffuzz/decfuzz.py --hours "$h" --seed "$(date +%s)" --out "$out/dec" --fledge "$f" >> "$out/dec.log" 2>&1 || alarm "dec failed with exit code $?: see dec.log"
    fi
    turn=$((turn + 1))
done
wait $diff || alarm "run.py failed with exit code $?: see diff.log"
kill $pause 2>/dev/null
[ ! -s "$out/alarms" ]
