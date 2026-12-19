#!/bin/bash
# Fuzzes the request parser of the http server (tests/fuzz/http_server.c) and the frame reader of websocket
# (tests/fuzz/websocket_frames.c) under ASan and UBSan.
# Usage: tests/fuzz.sh [fledge, unused]; FUZZ_SECONDS=600 FUZZ_JOBS=4 for a long run (default 10 s, 1 job).
here=$(realpath "$(dirname "$0")")
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*)
    # MinGW has no ASan or UBSan: the fuzzers run without them, and still check every answer and frame
    echo "note: tests/fuzz.sh on Windows runs without ASan/UBSan (MinGW has neither)"
    gcc -g -O1 -w "$here/fuzz/http_server.c" -o "$dir/fuzz" -lws2_32 || { echo "FAIL cannot build the fuzzer"; exit 1; }
    gcc -g -O1 -w "$here/fuzz/websocket_frames.c" -o "$dir/wsfuzz" -lws2_32 || { echo "FAIL cannot build the websocket fuzzer"; exit 1; } ;;
*)
    cc=$(command -v clang || command -v cc)
    cov=-fsanitize-coverage=trace-pc-guard # clang only; without it the mutator still runs, but blind
    "$cc" -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all $cov -w "$here/fuzz/http_server.c" -o "$dir/fuzz" -lpthread -ldl 2>/dev/null ||
        "$cc" -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -w "$here/fuzz/http_server.c" -o "$dir/fuzz" -lpthread -ldl || { echo "FAIL cannot build the fuzzer"; exit 1; }
    "$cc" -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -w "$here/fuzz/websocket_frames.c" -o "$dir/wsfuzz" -lpthread || { echo "FAIL cannot build the websocket fuzzer"; exit 1; } ;;
esac
bad=0 pids=
for j in $(seq "${FUZZ_JOBS:-1}"); do
    nice -n 10 "$dir/fuzz" "${FUZZ_SECONDS:-10}" $((j * 7919 + ${FUZZ_SEED:-$RANDOM})) > "$dir/out$j" 2>&1 &
    pids="$pids $!"
    nice -n 10 "$dir/wsfuzz" "$(( (${FUZZ_SECONDS:-10} + 1) / 2 ))" $((j * 104729 + ${FUZZ_SEED:-$RANDOM})) > "$dir/ws$j" 2>&1 &
    pids="$pids $!"
done
for p in $pids; do wait $p || bad=1; done
for j in $(seq "${FUZZ_JOBS:-1}"); do
    grep -q '^fuzz:' "$dir/out$j" && cat "$dir/out$j" || { echo "FAIL fuzz job $j:"; head -60 "$dir/out$j"; bad=1; }
    grep -q '^fuzz websocket:' "$dir/ws$j" && cat "$dir/ws$j" || { echo "FAIL websocket fuzz job $j:"; head -60 "$dir/ws$j"; bad=1; }
done
exit $bad
