#!/bin/bash
# Output that cannot be written is never taken for written, in every mode. The disk is full by a limit for the size of
# files (ulimit -f), or is /dev/full.
# Usage: tests/write_errors.sh [path to fledge]
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP write_errors: no ulimit -f and no /dev/full"; exit 0 ;; esac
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
    for n in 600 3000 30000; do
        o=$(small $m cut.wav $n 2>&1)
        [ "$o" = "cut.wav: File too large" ] || fail "$m: $n samples on a full disk: $o"
    done
    [ -c /dev/full ] || continue
    o=$($m /dev/full 100 2>&1)
    [ "$o" = "/dev/full: No space left on device" ] || fail "$m: /dev/full: $o"
done
[ $bad = 0 ] && echo "write errors: ok"
exit $bad
