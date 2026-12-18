#!/bin/bash
# Fuzzes the request parser of the http server (tests/fuzz/http_server.c) under ASan and UBSan.
# Usage: tests/fuzz.sh [fledge, unused]; FUZZ_SECONDS=600 FUZZ_JOBS=4 for a long run (default 10 s, 1 job).
here=$(realpath "$(dirname "$0")")
# the fuzzer needs AddressSanitizer and the POSIX server of std/http.c; neither is there with MinGW
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP tests/fuzz.sh: no ASan and no http server on Windows yet"; exit 0 ;; esac
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
cc=$(command -v clang || command -v cc)
cov=-fsanitize-coverage=trace-pc-guard # clang only; without it the mutator still runs, but blind
"$cc" -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all $cov -w "$here/fuzz/http_server.c" -o "$dir/fuzz" -lpthread -ldl 2>/dev/null ||
    "$cc" -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -w "$here/fuzz/http_server.c" -o "$dir/fuzz" -lpthread -ldl || { echo "FAIL cannot build the fuzzer"; exit 1; }
bad=0 pids=
for j in $(seq "${FUZZ_JOBS:-1}"); do
    nice -n 10 "$dir/fuzz" "${FUZZ_SECONDS:-10}" $((j * 7919 + ${FUZZ_SEED:-$RANDOM})) > "$dir/out$j" 2>&1 &
    pids="$pids $!"
done
for p in $pids; do wait $p || bad=1; done
for j in $(seq "${FUZZ_JOBS:-1}"); do
    grep -q '^fuzz:' "$dir/out$j" && cat "$dir/out$j" || { echo "FAIL fuzz job $j:"; head -60 "$dir/out$j"; bad=1; }
done
exit $bad
