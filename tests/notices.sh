#!/bin/bash
# THIRD-PARTY-NOTICES: every crate of Cargo.lock, every folder of vendor/ and every source that carries somebody's
# notice has an entry, and the file is up to date (tools/notices.py). Also that the check sees a missing entry, and
# that the release archive holds the file.
# Usage: tests/notices.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
py=python3; bad=0
fail() { echo "FAIL $*"; bad=1; }
out=$($py tools/notices.py --check 2>&1) || fail "$out"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
# a copy with a new crate, a new vendor folder and a new derived source
mkdir -p "$tmp/r/spec" "$tmp/r/include"
cp -R src std vendor tools "$tmp/r/"; cp Cargo.toml Cargo.lock THIRD-PARTY-NOTICES "$tmp/r/"; cp spec/licenses.md "$tmp/r/spec/"
printf '\n[[package]]\nname = "newcrate"\nversion = "9.9.9"\n' >> "$tmp/r/Cargo.lock"
mkdir "$tmp/r/vendor/newlib"; echo "int x;" > "$tmp/r/vendor/newlib/x.h"
echo "// Copyright (c) 2020 Somebody" > "$tmp/r/std/copied.c"
out=$($py "$tmp/r/tools/notices.py" --check 2>&1) && fail "a crate, a vendor folder and a copied source without entries were accepted"
for w in "crate newcrate 9.9.9" "vendor/newlib has no entry" "std/copied.c carries"; do
    echo "$out" | grep -q "$w" || fail "not reported: $w in: $out"
done
# in the archive, and installed
for f in tools/dist.sh install.sh install.ps1; do grep -q THIRD-PARTY-NOTICES $f || fail "$f leaves THIRD-PARTY-NOTICES out"; done
fledge=${1:-target/release/fledge}; [ -f "$fledge.exe" ] && fledge=$fledge.exe
a=$(bash tools/dist.sh "$fledge" "$tmp/d" test-target) || fail "tools/dist.sh"
tar -xzOf "$a" fledge-test-target/THIRD-PARTY-NOTICES 2>/dev/null | cmp -s - THIRD-PARTY-NOTICES ||
    $py -c 'import sys, zipfile; sys.exit(zipfile.ZipFile(sys.argv[1]).read("fledge-test-target/THIRD-PARTY-NOTICES") != open("THIRD-PARTY-NOTICES", "rb").read())' "$a" 2>/dev/null ||
    fail "the archive has no THIRD-PARTY-NOTICES"
[ $bad = 0 ] && echo "notices ok"
exit $bad
