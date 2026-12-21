#!/bin/bash
# Measures the benchmark tables of bench/README.md and bench/*/README.md again on this machine, with the same harnesses,
# and redraws their marks and charts. See bench/REPRODUCE.md.
#
# Usage: bench/reproduce.sh [--quick] [--only GROUPS] [--runs N] [--out DIR] [--write] [--save] [--allow-mismatch]
#   GROUPS   comma-separated, default all: core scripting modules[:NAME+NAME] threads flagship shaders real-shaders
#            parallel generics f32 embed jobs values interfaces scale untuned[:GROUP+GROUP] public[:SUITE+SUITE] objc variance.
#            The columns of C#, Java, Kotlin, Go, Swift and Zig (bench/langs.py) come with core, flagship and modules.
#   What cannot be measured by everybody is left out, and the summary says what and why.
#   --runs N repetitions of every harness (default: each group's own, below)
#   --quick  1 repetition of two small tables (modules:random+time), no variance; checks the pipeline
#   --out    where everything goes (default target/reproduce/DATE-TIME); the committed tables are not touched
#   --write  afterwards copy the changed READMEs, charts and the variance into the repository
#   --save   also bench/*.json, the numbers behind the summary charts (bench/final.sh uses it, with --write)
#   --allow-mismatch  measure even if rustc or clang differ from the versions the tables used
# Build first: cargo build --release. On a shared machine run it through the bench queue, one group per call:
#   job --bench bench/reproduce.sh --only core
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
# the same order as bench/final.sh: on an ARM64 Mac Homebrew's native programs before x86-64 ones of /usr/local
[ "$(uname -sm)" = "Darwin arm64" ] && PATH=/opt/homebrew/bin:$PATH
export PATH=$HOME/.cargo/bin:$PATH
py=${PYTHON:-$(command -v python3.15 || command -v python3)}
groups=all runs= out= write= allow= quick= save=
while [ $# -gt 0 ]; do
    case $1 in
        --quick) quick=1 ;;
        --only) groups=$2; shift ;;
        --runs) runs=$2; shift ;;
        --out) out=$2; shift ;;
        --write) write=1 ;;
        --save) save=--save ;;
        --allow-mismatch) allow=--allow-mismatch ;;
        -h | --help) sed -n '2,/^set -uo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        *) echo "reproduce: unknown argument $1" >&2; exit 2 ;;
    esac
    shift
done
if [ -n "$quick" ]; then
    [ "$groups" = all ] && groups=modules:random+time
    runs=${runs:-1}
fi
[ "$groups" = all ] && groups=core,scripting,modules,threads,flagship,shaders,real-shaders,parallel,generics,f32,embed,jobs,values,interfaces,scale,untuned,public,objc,variance
fledge=$root/target/release/fledge
[ -x "$fledge" ] || { echo "reproduce: build first: cargo build --release" >&2; exit 2; }
out=${out:-$root/target/reproduce/$(date +%Y%m%d-%H%M%S)}
mkdir -p "$out/tables" "$out/logs" "$out/charts" "$out/readme"
out=$(cd "$out" && pwd)
export BENCH_REPO=$root   # for inputs taken from the history of the repository
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL   # the llm benchmark uses its local mock only
summary=$out/SUMMARY.md

# 1. tools and machine
{
    echo "# Benchmark run $(date +%Y-%m-%d)"
    echo
    echo "\`bench/reproduce.sh$( [ -n "$quick" ] && echo ' --quick') --only $groups${runs:+ --runs $runs}\`"
    echo
    echo "## Machine"
    echo
    "$py" "$root/bench/reproduce.py" machine
    echo
    echo "## Tools (found, and what the committed tables used)"
    echo
} > "$summary"
"$py" "$root/bench/reproduce.py" versions $allow >> "$summary"
vstatus=$?
cat "$summary"
if [ $vstatus != 0 ]; then
    echo "reproduce: stopped; tool versions differ (see above, or $summary)" >&2
    exit 3
fi
load=$("$py" -c 'import os; print(int(os.getloadavg()[0]))')
[ "$load" -lt 16 ] || echo "reproduce: warning: load average $load; the tables used load below ~16 (README notes the load of each)" | tee -a "$summary" >&2

# 2. a copy of the tracked files of bench/ and the READMEs, so the harnesses (which write charts and results next
# to themselves) never touch the repository; the rest of the repository is linked
tree=$out/tree
mkdir -p "$tree"
(cd "$root" && git ls-files -z bench README.md | rsync -a --from0 --files-from=- ./ "$tree/")
for e in "$root"/* ; do
    n=$(basename "$e")
    [ -e "$tree/$n" ] || ln -s "$e" "$tree/$n"
done
[ -d "$root/bench/flagship/data" ] && ln -s "$root/bench/flagship/data" "$tree/bench/flagship/data"

# 3. the harnesses, one table file per group; default repetitions as in the committed tables
{ echo; echo "## Harnesses"; echo; echo "| group | command | minutes | result |"; echo "|---|---|---:|---|"; } >> "$summary"
bad=0
step() {  # step NAME COMMAND...: runs in the copy, stdout is the table, stderr the log
    local name=$1; shift
    local t0=$SECONDS
    echo "== $name: $*" >&2
    (cd "$tree" && "$@") > "$out/tables/$name.md" 2> "$out/logs/$name.log"
    local s=$?
    local res=ok; [ $s = 0 ] || { res="FAILED ($s), see logs/$name.log"; bad=1; }
    printf '| %s | `%s` | %.1f | %s |\n' "$name" "$*" "$(awk "BEGIN { print ($SECONDS - $t0) / 60 }")" "$res" >> "$summary"
    echo "   $res, $((SECONDS - t0)) s" >&2
}
skipped() { echo "| $1 | | | skipped: $2 |" >> "$summary"; echo "== $1: skipped, $2" >&2; }
IFS=, read -ra gs <<< "$groups"
for g in "${gs[@]}"; do
    case $g in
        core) step core "$py" bench/run.py "${runs:-5}" --min $save ;;
        scripting) step scripting "$py" bench/run.py "${runs:-5}" --scripting $save ;;
        modules | modules:*)
            names=${g#modules}; names=${names#:}
            [ -n "$names" ] || names=$(cd "$tree/bench/modules" && ls -d */ | tr -d / | while read -r m; do [ -f "$m/bench.py" ] && echo "$m"; done | tr '\n' +)
            IFS=+ read -ra ms <<< "$names"
            for m in "${ms[@]}"; do
                [ -n "$m" ] && step "module-$m" "$py" bench/modules/run.py "$m" "${runs:-5}" --min
            done ;;
        threads) step threads "$py" bench/run.py --threads "${runs:-5}" ;;
        flagship)
            step flagship "$py" bench/flagship/bench.py "${runs:-5}"
            step flagship-tables "$py" bench/flagship/tables.py ;;
        shaders)
            if [ "$(uname -s)" = Darwin ]; then step shaders "$py" bench/shaders/bench.py "${runs:-5}"
            else skipped shaders "needs macOS and Metal"; fi ;;
        parallel)
            if [ -f "$tree/bench/parallel/bench.py" ]; then
                step parallel-build "$py" bench/parallel/bench.py build
                for w in $(cd "$tree/bench/parallel/c" && ls *.c | sed 's/\.c$//'); do
                    step "parallel-$w" "$py" bench/parallel/bench.py measure "$w" --runs "${runs:-3}"
                done
                step parallel-tables "$py" bench/parallel/bench.py tables
            else
                skipped parallel "no bench/parallel in this checkout"
            fi ;;
        generics) step generics "$py" bench/generics/run.py "${runs:-5}" ;;
        f32) step f32 "$py" bench/f32/run.py --runs "${runs:-5}" ;;
        objc)
            if [ "$(uname -s)" = Darwin ]; then step objc "$py" bench/objc/run.py --runs "${runs:-5}"
            else skipped objc "needs macOS"; fi ;;
        real-shaders)
            if [ "$(uname -s)" = Darwin ]; then
                step real-shaders "$py" bench/shaders/real/bench.py "${runs:-3}"
                step real-shaders-tables "$py" bench/shaders/real/readme.py
            else skipped real-shaders "needs macOS and Metal"; fi ;;
        embed) step embed "$py" bench/embed/run.py "${runs:-5}" ;;
        jobs) step jobs "$py" bench/jobs/bench.py "${runs:-5}" --min ;;
        values)
            step points "$py" bench/points/bench.py "${runs:-5}" --min
            step ecs "$py" bench/ecs/bench.py "${runs:-5}" --min ;;
        interfaces) step interfaces "$py" bench/interfaces/run.py "${runs:-5}" ;;
        scale) step scale "$py" bench/scale/run.py --fledge --others --runs "${runs:-3}" ;;
        untuned | untuned:*)
            names=${g#untuned}; names=${names#:}
            IFS=+ read -ra ms <<< "${names:-gz-pack+gz-unpack+png-read+png-write+png-level+jpeg-read+jpeg-write+json+csv+regex+size}"
            for m in "${ms[@]}"; do step "untuned-$m" "$py" bench/untuned/bench.py "$m" "${runs:-5}" --min; done ;;
        public | public:*)
            names=${g#public}; names=${names#:}
            IFS=+ read -ra ms <<< "${names:-clbg+plb2+kostya+hanabi+awfy+techempower}"
            for m in "${ms[@]}"; do
                [ -f "$tree/bench/public/$m/bench.py" ] || { skipped "public-$m" "no bench.py in bench/public/$m"; continue; }
                if [ "$m" = techempower ] && ! { command -v wrk && command -v cargo; } > /dev/null; then skipped public-techempower "needs wrk, cargo and PostgreSQL"; continue; fi
                step "public-$m" "$py" -I "bench/public/$m/bench.py" measure "${runs:-5}"
                step "public-$m-tables" "$py" -I "bench/public/$m/bench.py" tables
            done ;;
        variance) step variance "$py" bench/reproduce.py variance "$out/variance.md" --sessions 3 --runs "${runs:-10}" ;;
        *) echo "reproduce: unknown group $g" >&2; exit 2 ;;
    esac
done

# what no group measures, by name
cat >> "$summary" <<'EOF'

## Left out

| what | why |
|---|---|
| bench/ai | needs a paid model service; only a design so far, without results |
| bench/public/multipl-e | new answers need a paid model service; the published ones are in the repository |
| AIVERSE (experiments/aiverse) | the engine is not public |
| bench/zero | needs the Zero compiler; with it: `python3 bench/zero/bench.py` |
| bench/rattle | needs x86-64 Linux and a separate download; it has no run times |
| bench/public/rosetta, bench/tokens.cjs | token counts, the same on every machine |
EOF
missing=$("$py" "$root/bench/reproduce.py" langs-missing)
[ -z "$missing" ] || echo "| columns $missing | not installed here |" >> "$summary"

# 4. marks and charts of the new tables, the numbers put into copies of the READMEs, their marks and charts again
{ echo; echo "## Tables merged into the READMEs (copies in readme/)"; echo; echo '```'; } >> "$summary"
for f in "$out"/tables/*.md; do
    [ -s "$f" ] && (cd "$tree" && "$py" bench/marks.py "$f" && "$py" bench/charts.py "$f") >> "$out/logs/charts.log" 2>&1
done
"$py" "$tree/bench/reproduce.py" merge "$tree" "$out"/tables/*.md | tee -a "$summary"
echo '```' >> "$summary"
changed=()
while IFS= read -r -d '' f; do
    rel=${f#"$tree"/}
    [ -L "$f" ] && continue
    cmp -s "$f" "$root/$rel" && continue
    changed+=("$rel")
    (cd "$tree" && "$py" bench/marks.py "$rel" && "$py" bench/charts.py "$rel") >> "$out/logs/charts.log" 2>&1
    mkdir -p "$out/readme/$(dirname "$rel")"
    cp "$f" "$out/readme/$rel"
done < <(find "$tree/README.md" "$tree/bench" -maxdepth 3 -name README.md -print0)
for f in "$tree"/bench/charts/*.svg; do   # the charts that changed
    cmp -s "$f" "$root/bench/charts/$(basename "$f")" || cp "$f" "$out/charts/"
done
(cd "$out" && for r in "${changed[@]+"${changed[@]}"}"; do git -c core.autocrlf=false diff --no-index -- "$root/$r" "readme/$r"; done) > "$out/readme.diff"

# 5. --write: into the repository
if [ -n "$write" ]; then
    for r in "${changed[@]+"${changed[@]}"}"; do cp "$out/readme/$r" "$root/$r"; echo "wrote $r"; done
    cp "$out"/charts/*.svg "$root/bench/charts/" 2>/dev/null && echo "wrote bench/charts/*.svg"
    if [ -n "$save" ]; then
        (cd "$root" && git ls-files 'bench/*.json') | while IFS= read -r f; do
            cmp -s "$tree/$f" "$root/$f" || { cp "$tree/$f" "$root/$f"; echo "wrote $f"; }
        done
    fi
    if [ -s "$out/variance.md" ]; then
        "$py" - "$root/bench/REPRODUCE.md" "$out/variance.md" <<'EOF'
import re, sys
doc, new = open(sys.argv[1]).read(), open(sys.argv[2]).read()
open(sys.argv[1], "w").write(re.sub(r"(<!-- variance -->\n).*?(\n<!-- /variance -->)", lambda m: m.group(1) + new.rstrip("\n") + m.group(2), doc, flags=re.S))
EOF
        echo "wrote the variance into bench/REPRODUCE.md"
    fi
fi
echo
echo "tables: $out/tables, charts: $out/charts, README copies: $out/readme (diff: $out/readme.diff), summary: $summary"
exit $bad
