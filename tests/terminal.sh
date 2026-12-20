#!/bin/bash
# Standard module terminal: keys read from a pipe, escapes written to stdout, colours off without a terminal.
# Usage: tests/terminal.sh [path to fledge]
unset NO_COLOR FORCE_COLOR
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
esc=$'\x1b'
keys=$(printf 'ab\x1b[A\x1b[B\x1b[C\x1b[D\r\t\x7f \x03\x1b[3~\x1bOP\xc3\xa9Z\x1b')
want=$(printf 'false\na,b,up,down,right,left,enter,tab,backspace,space,ctrl+c,delete,f1,\xc3\xa9,Z,escape\n%s[4;3Hx%s[2K\r\nplain' "$esc" "$esc")
cd "$here/media" || exit 1
for mode in run build release; do
    case $mode in
    run) out=$(printf '%s' "$keys" | NO_COLOR= "$fledge" run keys.fdg) ;;
    build) "$fledge" build keys.fdg -o "$dir/keys" >/dev/null && out=$(printf '%s' "$keys" | "$dir/keys") ;;
    release) "$fledge" build --release keys.fdg -o "$dir/keysr" >/dev/null && out=$(printf '%s' "$keys" | "$dir/keysr") ;;
    esac
    [ "$out" = "$want" ] || fail "keys $mode: $(printf '%q' "$out")"
done
out=$(printf '%s' "" | FORCE_COLOR=1 "$fledge" run keys.fdg | tail -1)
[ "$out" = "${esc}[31mplain${esc}[0m" ] || fail "FORCE_COLOR: $(printf '%q' "$out")"
out=$(printf '%s' "" | FORCE_COLOR=1 NO_COLOR=1 "$fledge" run keys.fdg | tail -1)
[ "$out" = "plain" ] || fail "NO_COLOR: $(printf '%q' "$out")"
exit $bad
