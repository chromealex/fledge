#!/bin/bash
# Runs every test: files in tests/ok through all modes (also the interpreter), then the shell tests.
# Usage: tests/run.sh [path to fledge]   (FAILED_LIST=FILE: the shell tests that fail are listed there)
# PART=NAME: only that part of tests/parts; PART=ok: only the files of tests/ok.
# --check-parts: only whether every script stands in exactly one part.
# TEST_LIMIT=SECONDS: a script or command that takes longer is stopped and fails by name (900 at first).
# The name of each script is printed before it runs, and its time after: the last name in a log that stops is the one
# that hangs.
# At the end it lists what this machine could not test: every line `SKIP what: why` of the shell tests, also of those
# that pass. A test that leaves something out must print such a line.
cd "$(dirname "$0")/.." || exit 1
unlisted= # scripts in no part: they run in part graphics, and the run fails all the same
check_parts() {
    local b=0 s n
    for s in tests/*.sh; do
        s=${s#tests/}; s=${s%.sh}; [ "$s" = run ] && continue
        n=$(sed -n 's/^[a-z]*://p' tests/parts | tr -s ' ' '\n' | grep -cxF -- "$s")
        [ "$n" = 1 ] || { echo "FAIL tests/$s.sh stands $n times in tests/parts, not once: edit tests/parts"; b=1; }
        [ "$n" = 0 ] && unlisted="$unlisted $s"
    done
    for s in $(sed -n 's/^[a-z]*://p' tests/parts); do
        [ -f "tests/$s.sh" ] || { echo "FAIL tests/parts names $s, and there is no tests/$s.sh"; b=1; }
    done
    for n in $(sed -n 's/^\([a-z]*\):.*/\1/p' tests/parts | sort -u); do # on Windows each part is a job
        grep -q "windows-x64[a-z-]*\":\"$n\"" .github/workflows/ci.yml || { echo "FAIL no Windows job of ci.yml runs part $n of tests/parts"; b=1; }
        grep -q "^        part: \[.*\b$n\b" .github/workflows/release.yml || { echo "FAIL no job of release.yml runs part $n of tests/parts"; b=1; }
    done
    return $b
}
bad=0
check_parts || bad=1
[ "$1" = --check-parts ] && exit $bad
[ "${PART:-graphics}" = graphics ] || unlisted=
scripts=$({ sed -n "s/^${PART:-[a-z]*}://p" tests/parts; echo "$unlisted"; } | tr -s ' ' '\n' | grep . | LC_ALL=C sort -u)
[ -n "$scripts" ] || [ "$PART" = ok ] || { echo "FAIL there is no part $PART in tests/parts"; exit 1; }
fledge=${1:-target/release/fledge}
secs=${TEST_LIMIT:-900}
# Stops a command after $secs seconds, with all it started: code 124. macOS has no `timeout`; Windows has another
# program of that name, found after the one of Git Bash.
if timeout --version >/dev/null 2>&1; then limit() { timeout -k 10 "$secs" "$@"; }
else limit() {
    perl -e 'my $s = shift; my $p = fork; if (!$p) { setpgrp(0, 0); exec @ARGV; exit 127 }
        $SIG{ALRM} = sub { kill "TERM", -$p; sleep 2; kill "KILL", -$p; waitpid $p, 0; exit 124 }; alarm $s; waitpid $p, 0;
        exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' "$secs" "$@"
}; fi
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
: > "$tmp/skips"
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
all=$SECONDS
for f in tests/ok/*.fdg; do
    case "${PART:-ok}" in ok | language) ;; *) break ;; esac
    from=$SECONDS; name=$f
    # Windows: a file of tests/ok_windows takes the place of the one of the same name (POSIX-only tests)
    [ -n "$win" ] && [ -f "tests/ok_windows/${f##*/}" ] && { echo "$f: SKIP its POSIX parts: tests/ok_windows/${f##*/} runs instead" >> "$tmp/skips"; f=tests/ok_windows/${f##*/}; }
    if [ -n "$win" ] && grep -q '"/tmp/' "$f"; then # Windows has no /tmp: the same tests with a folder that exists
        mkdir -p "$tmp/w"
        sed "s#/tmp/#$(cygpath -m "$tmp/w")/#g" "$f" > "$tmp/w/${f##*/}"
        f=$tmp/w/${f##*/}
    fi
    # a program without tests only runs: `fledge test` refuses it (FDG0031)
    tests=; grep -q '^test ' "$f" && tests=1
    [ -z "$tests" ] || out=$(limit "$fledge" test "$f") || fail "test $f: $out"
    python3 tools/tests_to_main.py "$f" "$tmp/all.fdg"
    limit "$fledge" run "$tmp/all.fdg" >"$tmp/run" 2>&1 || fail "run $f: $(cat "$tmp/run")"
    # the interpreter gives the same results as the compiled code
    if [ -n "$tests" ]; then
        out2=$(limit "$fledge" test --interpret "$f") || fail "test --interpret $f: $out2"
        [ "$out" = "$out2" ] || fail "test --interpret $f: report differs"
    fi
    limit "$fledge" run --interpret "$tmp/all.fdg" >"$tmp/out" 2>&1 || fail "run --interpret $f: $(head -c 600 "$tmp/out")"
    cmp -s "$tmp/run" "$tmp/out" || fail "run --interpret $f: output differs from run"
    for mode in "" --release; do
        if limit "$fledge" build $mode "$tmp/all.fdg" -o "$tmp/all" >"$tmp/log" 2>&1; then
            limit "$tmp/all" >"$tmp/out" 2>&1 || fail "build $mode $f: $(cat "$tmp/out")"
            cmp -s "$tmp/run" "$tmp/out" || fail "build $mode $f: output differs from run"
        else
            fail "build $mode $f: $(head -c 600 "$tmp/log")"
        fi
    done
    [ $((SECONDS-from)) -lt 10 ] || echo "time $((SECONDS-from)) s  $name"
done
echo "time $((SECONDS-all)) s  tests/ok"
run_script() {
    local s=tests/$1.sh from=$SECONDS code took
    shift
    echo "run  $s${1:+ $1}"
    limit bash "$s" "$fledge" "$@" >"$tmp/log" 2>&1; code=$?
    took=$((SECONDS-from))
    if [ $code != 0 ]; then
        [ -n "$FAILED_LIST" ] && echo "$s" >>"$FAILED_LIST"
        case $code in 124 | 137) [ $took -ge "$secs" ] && { fail "$s${1:+ $1}: stopped, it took longer than $secs s (TEST_LIMIT)"; tail -20 "$tmp/log"; } ;; esac
        fail "$s${1:+ $1} (exit $code): $(grep -m 12 "FAIL\|^[A-Za-z.]*Error: " "$tmp/log" || tail -5 "$tmp/log")"
        [ "$s" = tests/memory.sh ] && cat "$tmp/log"
    fi
    echo "time $took s  $s${1:+ $1}"
    grep -a '^SKIP' "$tmp/log" | sed "s#^#$s: #" >> "$tmp/skips"
}
for s in $scripts; do
    # On Windows, building every program with debug info can exceed one script's 900 s.
    if [ -n "$win" ] && [ "$s" = debug ]; then
        run_script debug --first
        run_script debug --second
    else
        run_script "$s"
    fi
done
echo "$(grep -c . "$tmp/skips") SKIP lines (not tested here):"
cat "$tmp/skips"
[ $bad = 0 ] && echo "all tests passed${PART:+ (part $PART)}"
exit $bad
