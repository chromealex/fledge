#!/bin/bash
# Memory that a loop keeps for each of its rounds, for every way to make a value, every place to store it and every
# public function of std, in all modes: tests/growth.py. What grows today stands in tests/growth_known.txt.
# Usage: tests/growth.sh [path to fledge] [--update] [--mode release,run,interpret] [part of a name]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}; shift
[ "$(uname -s)" = Darwin ] || { echo "SKIP growth: the list was measured on macOS, and other systems count memory in another way"; exit 0; }
exec python3 "$here/growth.py" "$fledge" "$@"
