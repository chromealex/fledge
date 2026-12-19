#!/bin/bash
# skills/fledge/SKILL.md, the skill for AI agents: its ```fledge example checks, passes its tests and is formatted,
# and every page it names exists (`fledge spec NAME`).
# Usage: tests/skill.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
bad=0
fail() { echo "FAIL $*"; bad=1; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
skill=skills/fledge/SKILL.md

awk '/^```fledge/{f=1;next}/^```/{f=0}f' "$skill" > "$tmp/example.fdg"
[ -s "$tmp/example.fdg" ] || fail "no fledge example in $skill"
out=$("$fledge" test "$tmp/example.fdg"); [ $? = 0 ] || fail "example: $out"
out=$("$fledge" fmt --check "$tmp/example.fdg"); [ $? = 0 ] || fail "example is not formatted: $out"
for page in $(grep -o 'fledge spec [a-z-]*' "$skill" | awk '{print $3}' | grep -v -x -e NAME -e MODULE | sort -u); do
    "$fledge" spec "$page" > /dev/null 2>&1 || fail "fledge spec $page"
done

[ $bad = 0 ] && echo "skill ok"
exit $bad
