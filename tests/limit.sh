#!/bin/bash
# tests/lib/limit.sh, which stops the programs of other tests that take too long: a planted program that waits forever
# and a planted endless loop are stopped, fail, and look different; other programs keep their output, input and exit code.
# Usage: tests/limit.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
. "$(dirname "$0")/lib/limit.sh"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
cat > "$dir/p.fdg" <<'P'
use time

fn main() {
	match args()[0] {
		"fine" => print("fine")
		"exit" => exit(7)
		"error" => assert len(args())==9
		"hang" => {
			while true { time.sleep(100000) }
		}
		_ => {
			var n = 0 // asks the system each time: C compilers may take a loop without effects out
			while n<1 { if file_exists("nosuch") { n += 1 } }
		}
	}
}
P
"$fledge" build "$dir/p.fdg" -o "$dir/p" > "$dir/log" || { fail "build: $(cat "$dir/log")"; exit 1; }
out=$(limit 120 "$dir/p" fine | tr -d '\r')
[ "$out" = fine ] || fail "the output of a program: $out"
out=$(echo text | limit 120 cat)
[ "$out" = text ] || fail "the input of a program: $out"
limit 120 "$dir/p" exit; st=$?; [ $st = 7 ] || fail "exit code 7 became $st"
limit 120 "$dir/p" error > /dev/null 2>&1; st=$?; [ $st = 101 ] || fail "exit code 101 became $st"
limit 120 "$dir/nosuch"; st=$?; [ $st = 127 ] || fail "a missing program gives $st"
[ -n "$win" ] || { limit 120 bash -c 'kill -9 $$'; st=$?; [ $st = 137 ] || fail "signal 9 became $st"; }
# the report goes to the standard error of the test (9), not to where the output of the program goes
for what in hang loop; do
    limit 5 "$dir/p" $what > "$dir/out" 2>&1 9> "$dir/$what"; st=$?
    [ $st = 124 ] || fail "$what: exit code $st, not 124"
    [ -s "$dir/out" ] && fail "$what: the report is in the output of the program: $(cat "$dir/out")"
    grep -q '^FAIL timeout after 5 s: ' "$dir/$what" || fail "$what: no report: $(cat "$dir/$what")"
done
if [ -z "$win" ]; then
    cpu() { sed -n 's/^FAIL | CPU time \([0-9.]*\) s.*/\1/p' "$dir/$1"; }
    awk "BEGIN { exit !($(cpu hang)+0 < 0.3 && $(cpu loop)+0 > 0.3) }" || fail "CPU time: $(cpu hang) s of the hang, $(cpu loop) s of the loop"
    if [ "$(uname)" = Darwin ]; then # where the main thread is
        grep -q '^FAIL | .*fledge_main.*sleep' "$dir/hang" || fail "hang: does not say where it waits: $(cat "$dir/hang")"
        grep -q '^FAIL | .*fledge_main' "$dir/loop" && ! grep -q '^FAIL | .*fledge_main.*sleep' "$dir/loop" || fail "loop: $(cat "$dir/loop")"
    else # with gdb the calls, without it (or where it may not look) the state of each thread
        for what in hang loop; do grep -qE '^(#[0-9]+ .*fledge_main|thread [0-9]+: state )' "$dir/$what" || fail "$what: no stacks: $(cat "$dir/$what")"; done
    fi
fi
[ -n "$SHOW" ] && cat "$dir/hang" "$dir/loop"
[ $bad = 0 ] && echo "limit: all passed"
exit $bad
