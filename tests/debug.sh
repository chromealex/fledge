#!/bin/bash
# Debugging (spec/debugging.md): stack traces of runtime errors with --trace in every mode; `fledge build -g`
# gives the same results as `fledge run` for every program of tests/ok; lldb stops, steps and prints variables
# of each kind (tests/debug/lldb.py); `fledge dap` over the Debug Adapter Protocol (tests/debug/dap.py).
# Usage: tests/debug.sh [path to fledge]
repo=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(cd "$(dirname "${1:-$repo/target/release/fledge}")" && pwd)/$(basename "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
cd "$repo/tests/debug" || exit 1
line() { grep -n "$1" "$2" | head -1 | cut -d: -f1; }
err=$(line ERROR deep.fdg) mid=$(line CALL-MIDDLE fail.fdg) top=$(line CALL-MAIN fail.fdg) tst=$(line CALL-TEST fail.fdg)
want="\"trace\":[{\"function\":\"pick\",\"file\":\"deep.fdg\",\"line\":$err},{\"function\":\"middle\",\"line\":$mid},{\"function\":\"main\",\"line\":$top}]"

# --trace: the calls that led to a runtime error, innermost first, with their files and lines
for mode in "run --trace" "run --interpret --trace"; do
    out=$("$fledge" $mode fail.fdg 2>&1)
    [ $? = 101 ] || fail "$mode: exit code, $out"
    case "$out" in *"$want"*) ;; *) fail "$mode: $out; want $want" ;; esac
done
for mode in "--trace" "--release --trace" "-g" "--release -g"; do
    if "$fledge" build $mode fail.fdg -o "$dir/fail" >"$dir/log" 2>&1; then
        out=$("$dir/fail" 2>&1)
        [ $? = 101 ] || fail "build $mode: exit code, $out"
        case "$out" in *"$want"*) ;; *) fail "build $mode: $out; want $want" ;; esac
    else
        fail "build $mode: $(head -c 600 "$dir/log")"
    fi
done
for mode in "test --trace" "test --interpret --trace"; do
    out=$("$fledge" $mode fail.fdg 2>&1)
    case "$out" in *"{\"function\":\"pick\",\"file\":\"deep.fdg\",\"line\":$err},{\"function\":\"middle\",\"line\":$mid},{\"function\":\"fails deep\",\"line\":$tst}]"*) ;; *) fail "$mode: $out" ;; esac
done
# without --trace nothing changes
out=$("$fledge" run fail.fdg 2>&1)
case "$out" in *trace*) fail "run without --trace: $out" ;; esac

# the C of debug builds (names, #line, types) and the calls kept for traces change no result
cd "$repo" || exit 1
for f in tests/ok/*.fdg; do
    python3 tools/tests_to_main.py "$f" "$dir/all.fdg"
    "$fledge" run "$dir/all.fdg" >"$dir/run" 2>&1 || continue
    "$fledge" run --trace "$dir/all.fdg" >"$dir/out" 2>&1
    cmp -s "$dir/run" "$dir/out" || fail "run --trace $f: output differs from run"
    if "$fledge" build -g "$dir/all.fdg" -o "$dir/all" >"$dir/log" 2>&1; then
        "$dir/all" >"$dir/out" 2>&1 || fail "build -g $f: $(head -c 600 "$dir/out")"
        cmp -s "$dir/run" "$dir/out" || fail "build -g $f: output differs from run"
    else
        fail "build -g $f: $(head -c 600 "$dir/log")"
    fi
    rm -rf "$dir/all.dSYM"
done

# debuggers
if [ "$(uname -s)" != Darwin ]; then
    echo "SKIP lldb tests: macOS only; gdb is tested here"
elif command -v lldb >/dev/null; then
    python3 tests/debug/lldb.py "$fledge" "$dir" || bad=1
    python3 tests/debug/lldb.py "$fledge" "$dir" --release || bad=1
    if xcrun -f lldb-dap >/dev/null 2>&1 || command -v lldb-dap >/dev/null; then
        python3 tests/debug/dap.py "$fledge" "$dir" || bad=1
    else
        echo "SKIP dap test: no lldb-dap"
    fi
else
    echo "SKIP lldb tests: no lldb"
fi
if [ "$(uname -s)" = Darwin ]; then
    echo "SKIP gdb test: not on macOS, where lldb is tested"
elif command -v gdb >/dev/null; then
    python3 tests/debug/gdb.py "$fledge" "$dir" || bad=1
else
    echo "SKIP gdb test: no gdb"
fi
[ $bad = 0 ] && echo "debug tests passed"
exit $bad
