#!/bin/bash
# The final benchmark run before a release: every table that README.md, bench/README.md and bench/*/README.md show, on one
# commit and a quiet machine, then charts and numbers made from them. Built on bench/reproduce.sh and the other harnesses.
#
# Usage: bench/final.sh COMMIT [--out DIR] [--only STEP,STEP] [--list]
#   COMMIT   the commit to measure; it has to be checked out, and target/release/fledge built from it
#   --out    tables, logs and the list of finished steps (default target/final/COMMIT). Start again with the same
#            folder after an interruption: finished steps are left out
#   --only   only these steps; --list prints all of them
# Environment: JOB, what runs one step alone on the machine ("…/job --bench"), and SLOT for builds ("…/job"); empty: directly.
#   QUIET_CORES (4), QUIET_LOAD (16): more than this from other programs and the run waits up to 10 minutes, then stops.
#   UNTUNED_DATA, UNTUNED_CORPORA: see bench/untuned/bench.py.
#
# Exit code 0: all steps done, bench/final.json written and the files ready to commit; 1: some steps failed, the others
# are done; 3: wrong commit or changed sources; 5: the machine is not quiet. Nothing is committed here.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd); cd "$root" || exit 1
py=$(command -v python3.15 || command -v python3)
commit= out= only= list=
while [ $# -gt 0 ]; do
    case $1 in
        --out) out=$2; shift ;;
        --only) only=,$2,; shift ;;
        --list) list=1 ;;
        --step) step=$2; shift ;;
        -h | --help) sed -n '2,/^set -uo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        -*) echo "final: unknown argument $1" >&2; exit 2 ;;
        *) commit=$1 ;;
    esac
    shift
done
modules=$(for f in bench/modules/*/bench.py; do basename "$(dirname "$f")"; done)
workloads=$(for f in bench/parallel/results/*.json; do basename "$f" .json; done | grep -v '^losses$')
programs=$("$py" -c 'import sys; sys.path.insert(0, "bench"); from summary import PROGRAMS, PARALLEL; print(*PROGRAMS, *PARALLEL)')
untuned="gz-pack gz-unpack png-read png-write jpeg-read jpeg-write json csv regex"
# first what README.md shows, then the rest
steps="core scripting $(for w in $workloads; do echo "parallel:$w"; done) $(for p in $programs; do echo "compile:$p"; done) shaders real-shaders
flagship jobs scale $(for m in $modules; do echo "modules:$m"; done) threads generics f32 embed $(for u in $untuned; do echo "untuned:$u"; done)"
[ -n "$list" ] && { printf '%s\n' $steps; exit 0; }
[ -n "$commit" ] || { echo "final: which commit? bench/final.sh COMMIT" >&2; exit 2; }
full=$(git rev-parse --verify -q "$commit^{commit}") || { echo "final: no commit $commit" >&2; exit 3; }
out=${out:-$root/target/final/${full:0:10}}
mkdir -p "$out/tables" "$out/logs" && out=$(cd "$out" && pwd)
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL

same_commit() {
    [ "$(git rev-parse HEAD)" = "$full" ] || { echo "final: $commit is not checked out" >&2; exit 3; }
    local changed; changed=$(git diff --name-only HEAD | grep -vE '^README\.md$|^bench/.*\.(md|json|svg)$')
    [ -z "$changed" ] || { echo "final: changed since the commit: $changed" >&2; exit 3; }
    target/release/fledge --version | grep -q "(${full:0:10})" || { echo "final: target/release/fledge is not built from $commit: cargo build --release" >&2; exit 3; }
}
others() { "$py" -c 'import os, sys; sys.path.insert(0, "bench"); import compile; b = compile.busy(); print(f"{b[1]:.1f} {os.getloadavg()[0]:.0f} {b[0]}")'; }
quiet() { awk -v c="${QUIET_CORES:-4}" -v l="${QUIET_LOAD:-16}" '{ exit !($1 <= c && $2 <= l) }' <<< "$1"; }
table() { "$@" > "$out/tables/$name.md"; }  # a harness that prints its tables
merge() {  # into the page of these tables, then its marks and charts
    "$py" bench/reproduce.py merge "$root" "$out/tables/$name.md" && "$py" bench/marks.py "bench/$name/README.md" && "$py" bench/charts.py "bench/$name/README.md"
}
reproduce() { rm -rf "$out/$name"; bench/reproduce.sh --only "$1" --out "$out/$name" --write --save && ! grep -q 'FAILED' "$out/$name/SUMMARY.md"; }

measure() {
    case $step in
        core | scripting | threads | flagship | shaders | generics | f32 | modules:*) reproduce "$step" ;;
        parallel:*) "$py" bench/parallel/bench.py measure "${step#*:}" ;;
        compile:*) "$py" bench/compile.py "${step#*:}" ;;
        real-shaders) "$py" bench/shaders/real/bench.py 5 && "$py" bench/shaders/real/readme.py ;;
        jobs) table "$py" bench/jobs/bench.py 5 && merge ;;
        scale) table "$py" bench/scale/run.py 10k 100k 1M --runs 3 && merge ;;
        embed) table "$py" bench/embed/run.py 5 && merge ;;
        untuned:*) "$py" bench/untuned/bench.py "${step#*:}" 5 --md="$out/untuned-${step#*:}.md" ;;
    esac
}

if [ -n "${step:-}" ]; then  # inside the benchmark's turn on the machine
    name=${step/:/-}
    for i in $(seq 30); do
        before=$(others)
        quiet "$before" && break
        [ "$i" = 30 ] && { echo "final: the machine is not quiet (cores of other programs, load, names): $before" >&2; exit 5; }
        sleep 15
    done
    t=$SECONDS; date=$(date '+%Y-%m-%d %H:%M')
    measure > "$out/logs/$name.log" 2>&1; s=$?
    after=$(others)
    result=ok; [ $s = 0 ] || result=failed
    # the load is the benchmark's own by now; the other programs are not
    [ $s = 0 ] && ! QUIET_LOAD=999 quiet "$after" && result=disturbed
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$step" "$result" "$date" "${full:0:10}" "$(((SECONDS - t + 30) / 60))" "$before" "$after" >> "$out/steps.tsv"
    echo "$step: $result, $(((SECONDS - t + 30) / 60)) min"
    exit 0
fi

same_commit
"$py" bench/reproduce.py versions --allow-mismatch > "$out/versions.md"
"$py" bench/reproduce.py machine > "$out/machine.md"
done_() { awk -F'\t' -v s="$1" '$1 == s { r = $2 } END { exit r != "ok" }' "$out/steps.tsv" 2>/dev/null; }
want() { [ -z "$only" ] || [[ $only == *,$1,* ]]; }
# what needs no quiet machine
if [ -z "$only" ] || [[ $only == *,parallel:* ]]; then
    [ -e "$out/built" ] || { ${SLOT:-} "$py" bench/parallel/bench.py build > "$out/logs/parallel-build.log" 2>&1 && touch "$out/built"; } || echo "final: the parallel programs do not build: $out/logs/parallel-build.log" >&2
fi
if [ -z "$only" ] || [[ $only == *,untuned:* ]]; then
    [ -e "$out/untuned-size.md" ] || ${SLOT:-} "$py" bench/untuned/bench.py size 1 --md="$out/untuned-size.md" > "$out/logs/untuned-size.log" 2>&1 || echo "final: untuned size failed: $out/logs/untuned-size.log" >&2
fi
for s in $steps; do
    want "$s" || continue
    done_ "$s" && continue
    same_commit
    ${JOB:-} bash bench/final.sh "$commit" --out "$out" --step "$s" 2>> "$out/logs/job.log" || { e=$?; tail -1 "$out/logs/job.log" >&2; exit $e; }
done

left=; for s in $steps; do want "$s" && ! done_ "$s" && left="$left $s"; done
all=; for s in $steps; do done_ "$s" || all="$all $s"; done
"$py" bench/parallel/bench.py tables > "$out/logs/parallel-tables.log" 2>&1 || left="$left parallel-tables"
rm -f bench/final.json
[ -n "$all$left" ] || "$py" - "$out" <<'P' || exit 1
import json, os, sys
out = sys.argv[1]
rows = [l.rstrip("\n").split("\t") for l in open(os.path.join(out, "steps.tsv"), encoding="utf-8")]
last = {r[0]: r for r in rows if r[1] == "ok"}
cells = lambda f: [[c.strip() for c in l.strip().strip("|").split("|")] for l in open(os.path.join(out, f), encoding="utf-8") if l.startswith("|") and "---" not in l]
machine = {r[0]: r[1] for r in cells("machine.md") if r[0]}
days = sorted({r[2][:10] for r in last.values()})
d = {"commit": next(iter(last.values()))[3], "date": days[0] if len(days) == 1 else f"{days[0]} to {days[-1]}", "machine": machine.get("CPU", ""),
     "system": machine.get("OS", ""), "versions": cells("versions.md"),
     "steps": {s: {"date": r[2], "minutes": int(r[4]), "others_before": r[5], "others_after": r[6]} for s, r in last.items()}}
with open("bench/final.json", "w", encoding="utf-8", newline="\n") as f:
    f.write(json.dumps(d, indent=1, ensure_ascii=False) + "\n")
P
"$py" bench/charts.py && "$py" bench/losses.py > "$out/losses.md" && cat "$out/losses.md" > bench/LOSSES.md || left="$left charts"
bash tests/bench.sh || left="$left tests/bench.sh"
awk -F'\t' '{ m += $5 } END { print "final: " m " minutes of measuring so far" }' "$out/steps.tsv"
[ -z "$left" ] || { echo "final: not done:$left (logs: $out/logs)"; exit 1; }
echo "final: done. Read README.md (the fixed words around the numbers), then commit README.md and bench/. Tables and logs: $out"
