#!/bin/bash
# Unpacks an archive of `tools/dist.sh --embed` into a fresh folder outside the checkout and builds its example there,
# with nothing but the files of the archive and the command that its EMBED.txt gives.
# Usage: tools/embed_check.sh ARCHIVE     prints "embed check passed" at the end
set -euo pipefail
[ -f "${1:-}" ] || { echo "FAIL usage: tools/embed_check.sh ARCHIVE"; exit 1; }
a=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cd "$work"
fail() { echo "FAIL embed check: $*"; exit 1; }
# Git Bash has no unzip
case $a in *.zip) python3 -m zipfile -e "$(cygpath -m "$a" 2>/dev/null || echo "$a")" . ;; *) tar -xzf "$a" ;; esac
cd fledge-embed-*
for f in libfledge.a fledge.h host.c fledge_bind.py EMBED.txt LICENSE THIRD-PARTY-NOTICES; do [ -s "$f" ] || fail "no $f"; done
grep -q EXPERIMENTAL EMBED.txt || fail "EMBED.txt does not say EXPERIMENTAL"
line=$(sed -n 's/^    \(cc .*\)/\1/p' EMBED.txt)
[ -n "$line" ] || fail "no command in EMBED.txt"
echo "+ $line"
$line || fail "the command of EMBED.txt fails"
./host > out 2>&1 || fail "host ends with an error: $(tail -3 out)"
for want in 'score: 12' 'shout: HI!HI!HI! (9 bytes)' '"code":"FDG1009"' 'main: done'; do
    grep -qF "$want" out || fail "host does not print $want: $(cat out)"
done
echo "embed check passed"
