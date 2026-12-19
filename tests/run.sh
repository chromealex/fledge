#!/bin/bash
# Runs every test: files in tests/ok through all modes (also the interpreter), then the shell tests.
# Usage: tests/run.sh [path to fledge]   (FAILED_LIST=FILE: the shell tests that fail are listed there)
# At the end it lists what this machine could not test: every line `SKIP what: why` of the shell tests, also of those
# that pass. A test that leaves something out must print such a line.
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
: > "$tmp/skips"
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
for f in tests/ok/*.fdg; do
    # Windows: a file of tests/ok_windows takes the place of the one of the same name (POSIX-only tests)
    [ -n "$win" ] && [ -f "tests/ok_windows/${f##*/}" ] && { echo "$f: SKIP its POSIX parts: tests/ok_windows/${f##*/} runs instead" >> "$tmp/skips"; f=tests/ok_windows/${f##*/}; }
    if [ -n "$win" ] && grep -q '"/tmp/' "$f"; then # Windows has no /tmp: the same tests with a folder that exists
        mkdir -p "$tmp/w"
        sed "s#/tmp/#$(cygpath -m "$tmp/w")/#g" "$f" > "$tmp/w/${f##*/}"
        f=$tmp/w/${f##*/}
    fi
    out=$("$fledge" test "$f") || fail "test $f: $out"
    python3 tools/tests_to_main.py "$f" "$tmp/all.fdg"
    "$fledge" run "$tmp/all.fdg" >"$tmp/run" 2>&1 || fail "run $f: $(cat "$tmp/run")"
    # the interpreter gives the same results as the compiled code
    out2=$("$fledge" test --interpret "$f") || fail "test --interpret $f: $out2"
    [ "$out" = "$out2" ] || fail "test --interpret $f: report differs"
    "$fledge" run --interpret "$tmp/all.fdg" >"$tmp/out" 2>&1 || fail "run --interpret $f: $(head -c 600 "$tmp/out")"
    cmp -s "$tmp/run" "$tmp/out" || fail "run --interpret $f: output differs from run"
    for mode in "" --release; do
        if "$fledge" build $mode "$tmp/all.fdg" -o "$tmp/all" >"$tmp/log" 2>&1; then
            "$tmp/all" >"$tmp/out" 2>&1 || fail "build $mode $f: $(cat "$tmp/out")"
            cmp -s "$tmp/run" "$tmp/out" || fail "build $mode $f: output differs from run"
        else
            fail "build $mode $f: $(head -c 600 "$tmp/log")"
        fi
    done
done
for s in tests/*.sh; do
    [ "$s" = tests/run.sh ] || bash "$s" "$fledge" >"$tmp/log" 2>&1 || { [ -n "$FAILED_LIST" ] && echo "$s" >>"$FAILED_LIST"; fail "$s: $(grep -m 12 FAIL "$tmp/log" || tail -5 "$tmp/log")"; [ "$s" = tests/memory.sh ] && cat "$tmp/log"; }
    [ "$s" = tests/run.sh ] || grep -a '^SKIP' "$tmp/log" | sed "s#^#$s: #" >> "$tmp/skips"
done
echo "$(grep -c . "$tmp/skips") SKIP lines (not tested here):"
cat "$tmp/skips"
[ $bad = 0 ] && echo "all tests passed"
exit $bad
