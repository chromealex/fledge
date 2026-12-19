# limit SECONDS COMMAND ARGS..: run a program of a test, and stop it when it takes longer: code 124, and lines that
# start with `FAIL timeout` on the standard error of the test, whatever the output of the command goes to (read this
# file with `.`; tests/lib/limit.pl does it).
# SECONDS is only for a hang, so 120 or more: macOS checks each new program when it starts for the first time, one
# after the other, which takes seconds on a busy machine and is no fault of the program.
limit_pl=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/limit.pl
exec 9>&2
limit() { perl "$limit_pl" "$@"; }
