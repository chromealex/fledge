#!/bin/bash
# The final benchmark run before a release: every table that README.md, bench/README.md and bench/*/README.md show, on one
# commit and a quiet machine, then charts and numbers made from them. Built on bench/reproduce.sh and the other harnesses.
#
# Usage: bench/final.sh COMMIT [--out DIR] [--only STEP,STEP] [--list]
#   COMMIT   the commit to measure; it has to be checked out, and target/release/fledge built from it
#   --out    tables, logs and the list of finished steps (default: a new folder target/final/COMMIT.XXXXXX, printed at the
#            start). Give the same folder after an interruption: finished steps are left out
#   --only   only these steps; --list prints all of them
# First everything is built, several harnesses at once and beside other work: each runs once with one repetition and leaves
# its programs and their SHA-256 (bench/builds.py). Then the steps measure, one at a time, and build nothing but what they
# time: compile:*, the build times of core and flagship, shaders, generics, scale; embed and f32 also build (a minute).
# Environment: JOB, what runs one step alone on the machine ("…/job --bench"), and SLOT for builds ("…/job"); empty: directly.
#   BUILDS (4): how many harnesses build at the same time.
#   QUIET_CORES (4), QUIET_LOAD (16): more than this from other programs and the run waits up to 10 minutes, then stops.
#   MIN_FREE (12): GB that have to stay free on the disk of --out while building; below that the build phase stops (exit
#   code 4; 6 GB on the system's disk). Programs, inputs and caches are in --out; the inputs and programs of fs, sqlite
#   and postgres are in the system's temporary folder, as they measure the disk or need a short path.
#   UNTUNED_DATA, UNTUNED_CORPORA: see bench/untuned/bench.py.
#
# Exit code 0: all steps done, bench/final.json written and the files ready to commit; 1: some steps failed, the others
# are done; 2: wrong arguments, or a tool is
# missing or an x86-64 program on an ARM64 Mac; 4: disk full while building; 3: wrong commit or changed sources; 5: the machine is not quiet. Nothing is committed here.
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd); cd "$root" || exit 1
# the native programs of Homebrew before x86-64 ones of /usr/local, rustup's compiler before all
[ "$(uname -sm)" = "Darwin arm64" ] && PATH=$HOME/.cargo/bin:/opt/homebrew/bin:$PATH && export PATH
py=$(command -v python3.15 || command -v python3)
commit= out= only= list= step= prepare=
while [ $# -gt 0 ]; do
    case $1 in
        --out) out=$2; shift ;;
        --only) only=,$2,; shift ;;
        --list) list=1 ;;
        --step) step=$2; shift ;;
        --build) prepare=$2; shift ;;
        -h | --help) sed -n '2,/^set -uo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        -*) echo "final: unknown argument $1" >&2; exit 2 ;;
        *) commit=$1 ;;
    esac
    shift
done
modules=$(for f in bench/modules/*/bench.py; do basename "$(dirname "$f")"; done)
workloads=$(for f in bench/parallel/results/*.json; do basename "$f" .json; done | grep -vE '^(losses|http)$')
programs=$("$py" -c 'import sys; sys.path.insert(0, "bench"); from summary import PROGRAMS, PARALLEL; print(*PROGRAMS, *PARALLEL)')
untuned="gz-pack gz-unpack png-read png-write jpeg-read jpeg-write json csv regex"
suites="clbg plb2 kostya hanabi awfy"
tasks=$(for s in $suites; do (cd "bench/public/$s" && "$py" -I -c 'import sys; s = sys.argv[1]; sys.argv = ["x"]; sys.path[:0] = [".", ".."]; import bench; print(*[f"public:{s}:{t}" for t in bench.TASKS])' "$s"); done)
# first what README.md shows, then the rest
steps="core scripting $(for w in $workloads; do echo "parallel:$w"; done) $(for p in $programs; do echo "compile:$p"; done) shaders real-shaders
flagship jobs scale $(for m in $modules; do echo "modules:$m"; done) threads values interfaces generics f32 embed parallel:http $tasks public:techempower $(for u in $untuned; do echo "untuned:$u"; done)"
[ -n "$list" ] && { printf '%s\n' $steps; exit 0; }
[ -n "$commit" ] || { echo "final: which commit? bench/final.sh COMMIT" >&2; exit 2; }
full=$(git rev-parse --verify -q "$commit^{commit}") || { echo "final: no commit $commit" >&2; exit 3; }
[ -n "$out" ] || { mkdir -p target/final && out=$(mktemp -d "$root/target/final/${full:0:10}.XXXXXX"); } || exit 1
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
reproduce() {
    rm -rf "${out:?}/$name"
    PYTHON=$py bench/reproduce.sh --only "$1" --out "$out/$name" "${@:2}" && ! grep -q 'FAILED' "$out/$name/SUMMARY.md"
}
# audio, image, window, f32, untuned and the real shaders need numpy and Pillow: the first Python that has them runs these
with_numpy() {
    local p
    for p in ${PYTHON_NUMPY:-} $(type -ap python3 python3.15 python3.14 python3.13 python3.12 python3.11 python3.10); do
        "$p" -c 'import numpy, PIL' 2>/dev/null && echo "$p" && return
    done
    echo "final: no python3 with numpy and Pillow: set PYTHON_NUMPY" >&2; echo "$py"
}

measure() {
    case $step in
        core | scripting | threads | values | interfaces | flagship | shaders | generics | f32 | modules:*) reproduce "$step" --write --save --allow-mismatch ;;  # a full run re-measures every table, also after a compiler update
        parallel:http) local kind; for kind in compiled scripting; do "$py" bench/parallel/bench.py measure http --table $kind --runs 2 || return 1; done ;;  # not t: the caller keeps its start time there
        parallel:*) "$py" bench/parallel/bench.py measure "${step#*:}" ;;
        compile:*) "$py" bench/compile.py "${step#*:}" ;;
        real-shaders) "$py" bench/shaders/real/bench.py 5 && "$py" bench/shaders/real/readme.py ;;
        jobs) table "$py" bench/jobs/bench.py 5 && merge ;;
        scale) table "$py" bench/scale/run.py 10k 100k 1M --runs 3 && merge ;;
        embed) table "$py" bench/embed/run.py 5 && merge ;;
        public:techempower) (cd bench/public/techempower && "$py" -I bench.py measure 3; s=$?; bash tools/pg.sh stop; exit $s) ;;
        public:*)  # bf-mandel takes 12 minutes with one run of each
            local suite=${step#*:} n=5; [ "$step" = public:kostya:bf-mandel ] && n=1
            (cd "bench/public/${suite%%:*}" && "$py" -I bench.py measure $n "${suite#*:}") ;;
        untuned:*) "$py" bench/untuned/bench.py "${step#*:}" 5 --md="$out/untuned-${step#*:}.md" ;;
    esac
}

build() {  # one harness, with one repetition; the same folders as in measure, so that the commands are the same
    case $1 in
        core | scripting | threads | values | modules:*) reproduce "$1" --runs 1 --allow-mismatch ;;
        jobs) "$py" bench/jobs/bench.py 1 > "$out/logs/build-$name.md" ;;
        parallel) "$py" bench/parallel/bench.py build ;;
        http) "$py" bench/parallel/bench.py build http && "$py" -c 'import sys; sys.path.insert(0, "bench"); import builds; builds.seal("target/parallel")' ;;
        public:*) (cd "bench/public/${1#*:}" && "$py" -I bench.py build) ;;
        untuned)  # one after the other: they share a folder
            "$py" bench/untuned/bench.py size 1 --md="$out/untuned-size.md" || return 1
            for u in $untuned; do BENCH_STEP=untuned-$u "$py" bench/untuned/bench.py "$u" 1 --md="$out/logs/build-untuned-$u.md" || return 1; done ;;
    esac
}

case ${prepare:-$step} in modules:audio | modules:image | modules:window | f32 | untuned* | real-shaders) py=$(with_numpy) ;; esac
export BENCH_BUILDS=$out/builds GOCACHE=$out/cache/go FLEDGE_CACHE=$out/cache/fledge
mkdir -p "$out/tmp" "$out/cache"
case ${prepare:-$step} in modules:fs | modules:sqlite | modules:postgres | "") ;; *) export TMPDIR=$out/tmp ;; esac
if [ -n "$prepare" ]; then
    name=${prepare//:/-}
    BENCH_STEP=$name BENCH_PHASE=build build "$prepare" > "$out/logs/build-$name.log" 2>&1 && touch "$out/built/$name" && echo "built: $prepare" && exit 0
    echo "final: $prepare does not build or run: $out/logs/build-$name.log" >&2; exit 1
fi
if [ -n "$step" ]; then  # inside the benchmark's turn on the machine
    name=${step//:/-}
    for i in $(seq 30); do
        before=$(others)
        quiet "$before" && break
        [ "$i" = 30 ] && { echo "final: the machine is not quiet (cores of other programs, load, names): $before" >&2; exit 5; }
        sleep 15
    done
    t=$SECONDS; date=$(date '+%Y-%m-%d %H:%M')
    BENCH_STEP=$name BENCH_PHASE=measure measure > "$out/logs/$name.log" 2>&1; s=$?
    after=$(others)
    result=ok; [ $s = 0 ] || result=failed
    # the load is the benchmark's own by now; the other programs are not
    [ $s = 0 ] && ! QUIET_LOAD=999 quiet "$after" && result=disturbed
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$step" "$result" "$date" "${full:0:10}" "$(((SECONDS - t + 30) / 60))" "$before" "$after" >> "$out/steps.tsv"
    echo "$step: $result, $(((SECONDS - t + 30) / 60)) min"
    exit 0
fi

same_commit
echo "final: $out (to go on after an interruption: --out $out)"
"$py" bench/native.py > "$out/tools.md"; e=$?; cat "$out/tools.md"; [ $e = 0 ] || exit 2
"$py" bench/reproduce.py versions --allow-mismatch > "$out/versions.md"
"$py" bench/reproduce.py machine > "$out/machine.md"
done_() { awk -F'\t' -v s="$1" '$1 == s { r = $2 } END { exit r != "ok" }' "$out/steps.tsv" 2>/dev/null; }
want() { [ -z "$only" ] || [[ $only == *,$1,* ]]; }
# 1. build
mkdir -p "$out/built" "$out/builds"
for s in $steps; do
    want "$s" && ! done_ "$s" || continue
    case $s in
        core | scripting | jobs | threads | values | modules:*) echo "$s" ;;
        parallel:http) echo http ;;
        parallel:*) echo parallel ;;
        public:*) s=${s#*:}; echo "public:${s%%:*}" ;;
        untuned:*) echo untuned ;;
    esac
done | sort -u | while read -r s; do [ -e "$out/built/${s//:/-}" ] || echo "$s"; done > "$out/to-build"
t=$SECONDS
# a harness that does not build is named here and fails again below, where it counts
free() { df -k "$1" | awk 'END { print int($4 / 1024 / 1024) }'; }  # GB
if [ -s "$out/to-build" ]; then
    echo "final: building with $(free "$out") GB free at $out, $(free /) GB on the system's disk"
    set -m  # a process group of its own, so that all of it can be stopped
    xargs -P "${BUILDS:-4}" -I '{}' ${SLOT:-} bash bench/final.sh "$full" --out "$out" --build '{}' < "$out/to-build" &
    builders=$!; set +m
    trap 'kill -TERM -- -$builders 2>/dev/null; exit 130' INT TERM
    low=999
    while kill -0 $builders 2>/dev/null; do
        f=$(free "$out"); [ "$f" -ge "$low" ] || low=$f
        if [ "$f" -lt "${MIN_FREE:-12}" ] || [ "$(free /)" -lt 6 ]; then
            kill -TERM -- -$builders; wait $builders 2>/dev/null
            echo "final: building stopped: $f GB free at $out, $(free /) GB on the system's disk" >&2; exit 4
        fi
        sleep 5
    done
    wait $builders; trap - INT TERM
    echo "final: built in $(((SECONDS - t + 30) / 60)) min; $(du -sh "$out" | cut -f1) in $out, lowest free space $low GB"
fi
[ -z "${BUILD_ONLY:-}" ] || exit 0

# 2. measure
for s in $steps; do
    want "$s" || continue
    done_ "$s" && continue
    same_commit
    ${JOB:-} bash bench/final.sh "$full" --out "$out" --step "$s" 2>> "$out/logs/job.log" || { e=$?; tail -1 "$out/logs/job.log" >&2; exit $e; }
done

left=; for s in $steps; do want "$s" && ! done_ "$s" && left="$left $s"; done
all=; for s in $steps; do done_ "$s" || all="$all $s"; done
"$py" bench/parallel/bench.py tables > "$out/logs/parallel-tables.log" 2>&1 || left="$left parallel-tables"
for d in bench/public/*/; do  # the tables of the suites that were measured
    d=$(basename "$d")
    grep -q "^public:$d.*	ok	" "$out/steps.tsv" 2>/dev/null && { (cd "bench/public/$d" && "$py" -I bench.py tables) > "$out/logs/public-$d-tables.log" 2>&1 || left="$left public-$d-tables"; }
done
"$py" bench/public/summary.py || left="$left public-summary"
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
"$py" bench/typed.py --since HEAD --versions > "$out/typed.txt" || left="$left typed-numbers"
bash tests/bench.sh || left="$left tests/bench.sh"
awk -F'\t' '{ m += $5 } END { print "final: " m " minutes of measuring so far" }' "$out/steps.tsv"
[ -s "$out/builds/inside.tsv" ] && echo "final: built during a measurement, $(cut -f1 "$out/builds/inside.tsv" | sort | uniq -c | tr -s ' \n' ' ')($out/builds/inside.tsv)"
echo "final: sentences with numbers that no script updates (read them):"; cat "$out/typed.txt"
[ -z "$all" ] && sort -u "$out/builds/folders" 2>/dev/null | while read -r d; do [[ $d =~ /fledge-[0-9a-f]{12}-[0-9]+$ ]] && rm -rf "$d"; done
[ -z "$left" ] || { echo "final: not done:$left (logs: $out/logs)"; exit 1; }
echo "final: done. Read README.md (the fixed words around the numbers), then commit README.md and bench/. Tables and logs: $out"
