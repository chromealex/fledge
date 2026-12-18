#!/bin/bash
# Keeps the fuzzers of tools/difffuzz running on at most 4 cores, at low priority:
#   3 workers of the differential program fuzzer (run.py), and one core that takes turns between the front-end
#   fuzzer (parsefuzz.py), the decoder fuzzer (decfuzz.py) and, once bench/public/tests.txt exists, the fuzzer of the
#   public benchmark ports (public.py), half an hour each.
# Usage: tools/difffuzz/campaign.sh [HOURS=8] [OUT=target/fuzz-campaign]
# Then: tools/difffuzz/report.py OUT   (hours, programs and findings per target)
# Findings: OUT/diff/findings/*/ (small.fdg is the reduced program), OUT/front/findings, OUT/dec/findings,
# OUT/public/findings.
cd "$(dirname "$0")/../.." || exit 1
hours=${1:-8}
out=${2:-target/fuzz-campaign}
mkdir -p "$out"
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL ANTHROPIC_API_KEY OPENAI_API_KEY
[ -x target/release/fledge ] || nice -n 10 cargo build --release -j 6 || exit 1
# a copy of the compiler, so that rebuilding during the campaign does not disturb it
cp target/release/fledge "$out/fledge" || exit 1
f=$(pwd)/$out/fledge
end=$(($(date +%s) + $(python3 -c "print(int($hours * 3600))")))
nice -n 10 python3 tools/difffuzz/run.py --jobs 3 --hours "$hours" --seed "$(date +%s)000" --out "$out/diff" --fledge "$f" >> "$out/diff.log" 2>&1 &
diff=$!
trap 'kill $diff 2>/dev/null; pkill -P $$ 2>/dev/null; exit 0' INT TERM
turn=0
while [ "$(date +%s)" -lt "$end" ]; do
    left=$(( (end - $(date +%s)) ))
    h=$(python3 -c "print(min(0.5, $left / 3600))")
    kinds=2; [ -f bench/public/tests.txt ] && kinds=3
    if [ $((turn % kinds)) = 2 ]; then
        nice -n 10 python3 tools/difffuzz/public.py --hours "$h" --seed "$(date +%s)" --out "$out/public" --fledge "$f" >> "$out/public.log" 2>&1
    elif [ $((turn % kinds)) = 0 ]; then
        nice -n 10 python3 tools/difffuzz/parsefuzz.py --hours "$h" --seed "$(date +%s)" --out "$out/front" --fledge "$f" >> "$out/front.log" 2>&1
    else
        nice -n 10 python3 tools/difffuzz/decfuzz.py --hours "$h" --seed "$(date +%s)" --out "$out/dec" --fledge "$f" >> "$out/dec.log" 2>&1
    fi
    turn=$((turn + 1))
done
wait $diff
