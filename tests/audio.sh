#!/bin/bash
# Standard module audio: playing and recording on miniaudio's null device, which has no sound (FLEDGE_AUDIO=null).
# Usage: tests/audio.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
want=$(printf '2\n0\n0\n4410')
cd "$here/media" || exit 1
export FLEDGE_AUDIO=null
out=$("$fledge" run play.fdg 2>&1); [ "$out" = "$want" ] || fail "run: $out"
"$fledge" build play.fdg -o "$dir/p" >/dev/null && out=$("$dir/p" 2>&1); [ "$out" = "$want" ] || fail "build: $out"
"$fledge" build --release play.fdg -o "$dir/pr" >/dev/null && out=$("$dir/pr" 2>&1); [ "$out" = "$want" ] || fail "release: $out"
exit $bad
