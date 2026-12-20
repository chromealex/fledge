#!/bin/bash
# Output that cannot be written is never taken for written, in every mode. The disk is full by a limit for the size of
# files (ulimit -f), or is /dev/full.
# Usage: tests/write_errors.sh [path to fledge]
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1; echo "SKIP write_errors: no ulimit -f, /dev/full or SIGPIPE on Windows" ;; esac
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*" | head -c 500; echo; bad=1; }
build() { # file: the four ways to run it, into $modes
    "$fledge" build "$1.fdg" -o "$1-fast" > log 2>&1 && "$fledge" build --release "$1.fdg" -o "$1-rel" >> log 2>&1 || fail "$1: $(cat log)"
    modes=("$fledge run $1.fdg" "$fledge run --interpret $1.fdg" "./$1-fast" "./$1-rel")
}
# files of at most 1 block (512 bytes or 1 KB); without the signal, so that write gives an error
small() { (trap '' XFSZ; ulimit -f 1; exec "$@"); }

# a WAV file: the last part of it is written when it is closed
cat > wav.fdg <<'FLEDGE'
use audio

fn main() {
	let n = int(args()[1])
	if let _ = audio.write(args()[0], audio.Sound { rate: 8000, channels: 1, samples: array(n, 0.5) }) {
		print("written")
	} else e {
		print(e)
	}
}
FLEDGE
build wav
for m in "${modes[@]}"; do
    o=$($m ok.wav 3000 2>&1)
    [ "$o" = written ] && [ "$(wc -c < ok.wav | tr -d ' ')" = 6044 ] || fail "$m: a whole file: $o"
    o=$($m missing/out.wav 100 2>&1)
    [[ $o == "missing/out.wav: "* ]] || fail "$m: cannot create the file: $o"
    [ -z "$win" ] || continue
    for n in 600 3000 30000; do
        o=$(small $m cut.wav $n 2>&1)
        [ "$o" = "cut.wav: File too large" ] || fail "$m: $n samples on a full disk: $o"
    done
    [ -c /dev/full ] || continue
    o=$($m /dev/full 100 2>&1)
    [ "$o" = "/dev/full: No space left on device" ] || fail "$m: /dev/full: $o"
done

# print: the program goes on, and says at its end that output is missing
cat > out.fdg <<'FLEDGE'
fn main() {
	let n = int(args()[0])
	for i in 0..n {
		print("a line of output")
	}
	write_file("end.txt", "")
	if len(args()) > 1 {
		exit(int(args()[1]))
	}
}
FLEDGE
cat > stop.fdg <<'FLEDGE'
fn main() {
	for i in 0..5000 {
		print("a line of output")
	}
	print([1][int(args()[0])])
}
FLEDGE
build stop
stops=("${modes[@]}")
build out
said="the output could not be written"
for i in 0 1 2 3; do
    m=${modes[$i]}
    $m 100 > whole.txt 2> err; c=$?
    [ $c = 0 ] && [ ! -s err ] && [ "$(wc -l < whole.txt | tr -d ' ')" = 100 ] || fail "$m: no error: $c $(cat err)"
    # A read-only stdout fails on Windows too. Check the last flush and a write before it.
    for n in 100 5000; do
        rm -f end.txt
        $m $n 1< whole.txt 2> err; c=$?
        [ $c = 1 ] && [ -f end.txt ] && grep -q "^$said" err || fail "$m: $n lines on read-only stdout: $c $(cat err)"
    done
    $m 5000 7 1< whole.txt 2> err; c=$?
    [ $c = 7 ] && grep -q "^$said" err || fail "$m: exit(7) on read-only stdout: $c $(cat err)"
    [ -z "$win" ] || continue
    for n in 100 5000; do # in the last flush, and before
        rm -f end.txt
        small $m $n > cut.txt 2> err; c=$?
        [ $c = 1 ] && [ -f end.txt ] && grep -q "^$said" err || fail "$m: $n lines on a full disk: $c $(cat err)"
    done
    small $m 5000 0 > cut.txt 2> err; c=$?
    [ $c = 1 ] && grep -q "^$said" err || fail "$m: exit(0) on a full disk: $c $(cat err)"
    small $m 5000 7 > cut.txt 2> err; c=$?
    [ $c = 7 ] && grep -q "^$said" err || fail "$m: exit(7) on a full disk: $c $(cat err)"
    small ${stops[$i]} 5 > cut.txt 2> err; c=$?
    [ $c = 101 ] && grep -q FDG1001 err || fail "${stops[$i]}: a runtime error on a full disk: $c $(cat err)"
    if [ -c /dev/full ]; then
        $m 1 > /dev/full 2> err; c=$?
        [ $c = 1 ] && [ "$(cat err)" = "$said: No space left on device" ] || fail "$m: /dev/full: $c $(cat err)"
    fi
    # the reader of a pipe leaves: a built program ends at once. Python gives it the signal back, which CI ignores
    [[ $m == ./* ]] || continue
    rm -f end.txt
    python3 -c 'import os, signal, sys; signal.signal(signal.SIGPIPE, signal.SIG_DFL); os.execv(sys.argv[1], sys.argv[1:])' \
        $m 1000000000 2> err | head -1 > /dev/null; c=${PIPESTATUS[0]}
    [ $c = 141 ] && [ ! -e end.txt ] && [ ! -s err ] || fail "$m: a closed pipe: $c $(cat err)"
done
[ $bad = 0 ] && echo "write errors: ok"
exit $bad
