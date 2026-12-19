#!/bin/bash
# image.read and audio.read from pipes, which cannot be read twice: the same result or error as from the file.
# Usage: tests/pipes.sh [path to fledge]
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) echo "SKIP pipes: no /dev/stdin or mkfifo"; exit 0 ;; esac
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
. "$(dirname "$0")/lib/limit.sh"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0

cat > make.fdg <<'FLEDGE'
use image
use audio

fn main() {
	let a = image.new(200, 150, 0x336699FF)
	for y in 0..150 {
		for x in 0..200 {
			image.set(a, x, y, long((x*y)%256)<<24|long((x*7+y*3)%256)<<16|0x55FF)
		}
	}
	image.write("a.png", a)?
	image.write("a.jpg", a)?
	image.write("a.bmp", a)?
	audio.write("a.wav", audio.tone(440.0, 0.5, "sine"))?
}
FLEDGE
cat > read.fdg <<'FLEDGE'
use image
use audio

fn main() {
	let a = args()
	var sum: long = 0
	if a[1]=="sound" {
		if let s = audio.read(a[0]) {
			for x in s.samples {
				sum = (sum*31+long(x*30000.0)+40000)&0xFFFFFFFFFF
			}
			print(str(s.rate)+" "+str(len(s.samples))+" "+str(sum))
		} else e {
			print("error"+slice(e, len(a[0]), len(e)))
		}
		return
	}
	if let img = image.read(a[0]) {
		for b in img.pixels {
			sum = (sum*31+b)&0xFFFFFFFFFF
		}
		print(str(img.width)+"x"+str(img.height)+" "+str(sum))
	} else e {
		print("error"+slice(e, len(a[0]), len(e)))
	}
}
FLEDGE
"$fledge" run make.fdg || { echo "FAIL pipes: cannot make the files"; exit 1; }
"$fledge" build --release read.fdg -o read_release > log 2>&1 || { cat log; exit 1; }
"$fledge" build read.fdg -o read_fast > log 2>&1 || { cat log; exit 1; }
for f in png jpg bmp wav; do
	head -c 700 a.$f > cut_$f
	head -c 20 a.$f > head_$f
	head -c 2 a.$f > two_$f
done
: > empty
mkfifo fifo

# a reader that waits forever is stopped
run() { # MODE FILE KIND
	case $1 in
	release) limit 120 ./read_release "$2" "$3" ;;
	fast) limit 120 ./read_fast "$2" "$3" ;;
	jit) limit 120 "$fledge" run read.fdg "$2" "$3" ;;
	interpret) limit 120 "$fledge" run --interpret read.fdg "$2" "$3" ;;
	esac 2>&1
}
same() { # WHAT WANT GOT
	[ "$2" = "$3" ] || { echo "FAIL pipes: $1: from the file '$2', from the pipe '$3'"; bad=1; }
}
for mode in interpret jit fast release; do
	for f in a.png a.jpg a.bmp a.wav cut_png cut_jpg cut_bmp cut_wav head_png head_jpg head_wav two_png two_jpg two_wav empty; do
		kind=picture
		case $f in *wav) kind=sound ;; esac
		want=$(run $mode $f $kind)
		case $f in a.*) case $want in error* | *'"ok":false'*) echo "FAIL pipes: $mode $f: $want"; bad=1 ;; esac ;; esac
		same "$mode, cat $f" "$want" "$(cat $f | run $mode /dev/stdin $kind)"
		# the first bytes come late and in small pieces
		same "$mode, slow $f" "$want" "$( { head -c 2 $f; sleep 0.05; tail -c +3 $f | head -c 9; sleep 0.05; tail -c +12 $f; } | run $mode /dev/stdin $kind)"
		same "$mode, $f as standard input" "$want" "$(run $mode /dev/stdin $kind < $f)"
		cat $f > fifo &
		same "$mode, fifo $f" "$want" "$(run $mode fifo $kind)"
		wait
	done
done
[ $bad = 0 ] && echo "pipes: all passed"
exit $bad
