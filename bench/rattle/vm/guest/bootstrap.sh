#!/bin/bash
# bootstrap.sh LAST: the steps of Rattle's own bootstrap.sh (Copyright 2026 Anthropic PBC, Apache-2.0), up to stage
# LAST, but each with a mark, so a second run goes on after the last step that ended. Changed: the marks, the copies in
# /exchange/keep, and that stages 0-2 are enough to get a whole compiler (3-5 only make it fast and check that it
# builds itself alike). Stage 1 also goes on by itself: reference/stage0/stage0.sh keeps its finished parts in WORK.
set -euo pipefail
last=$1
cd /work/rattle/rattle
source bootstrap/steps.sh
mkdir -p build/stage{1..5} build/done /exchange/keep
export ANTT_CACHE_DIR=$PWD/build/stage1/antt-cache

step_once() { # step_once NAME COMMAND...
	[ ! -e "build/done/$1" ] || { echo "$(date +%T) $1: done before"; return; }
	echo "$(date +%T) $1 ..."
	local start=$SECONDS
	"${@:2}"
	echo "$((SECONDS - start)) s" > "build/done/$1"
	echo "$(date +%T) $1: $((SECONDS - start)) s; $(df -h / | awk 'NR == 2 { print $4 }') free"
}
keep() { install -D "$1" "/exchange/keep/$2"; sha256sum "/exchange/keep/$2"; }

stage2() {
	compile_with_prover build/stage1/bootstrap build/stage2
	build_image
	link build/stage1/bootstrap build/stage2 rattle --image $image
}
stage3() {
	optimize build/stage2/rattle build/stage3
	link build/stage2/rattle build/stage3 rattle --image $image
}
stage_o3() {
	optimize build/stage$(($1 - 1))/rattle build/stage$1 -O3 --profile compiler/cli/rattle/profile.txt
	link build/stage$(($1 - 1))/rattle build/stage$1 rattle --image $image
}

# shown elsewhere as minutes without a word: one line each 5 minutes
( while sleep 300; do echo "$(date +%T) .. load $(cut -d' ' -f1 /proc/loadavg), $(awk '/^MemAvailable/ { print int($2 / 1048576) }' /proc/meminfo) GB memory free, $(ls build/stage1/bootstrap.work/src 2>/dev/null | wc -l) modules of stage 1"; done ) &
trap "kill $! 2>/dev/null" EXIT

step_once 0-antt build_antt
step_once 0-sources generate_sources
step_once 0-mounts bootstrap/mounts/generate.sh
step_once 1 compile_with_antt build/stage1/bootstrap
keep build/stage1/bootstrap stage1-bootstrap
step_once 2 stage2
keep build/stage2/rattle stage2-rattle
install build/stage2/rattle build/rattle
if [ "$last" -ge 3 ]; then step_once 3 stage3; keep build/stage3/rattle stage3-rattle; install build/stage3/rattle build/rattle; fi
for n in 4 5; do
	[ "$last" -ge $n ] || continue
	step_once $n stage_o3 $n
	keep build/stage$n/rattle stage$n-rattle
	install build/stage$n/rattle build/rattle
done
[ "$last" -lt 5 ] || { diff --recursive --brief build/stage4 build/stage5 && echo "stages 4 and 5 are equal"; }
echo "$(date +%T) ready: build/rattle is stage $last, $(sha256sum < build/rattle)"
