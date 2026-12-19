#!/bin/bash
# Packs a built compiler into a release archive: fledge-TARGET.tar.gz (fledge-TARGET.zip on Windows) and its .sha256.
# The binary carries the runtime, the C of the standard modules and the spec pages, so the archive holds only
# the binary, LICENSE, THIRD-PARTY-NOTICES, README.md and CHANGELOG.md, in a folder fledge-TARGET.
# Usage: tools/dist.sh [BINARY] [OUT_DIR] [TARGET]
#   BINARY   default target/release/fledge (fledge.exe on Windows)
#   OUT_DIR  default dist
#   TARGET   default from rustc -vV (x86_64-unknown-linux-gnu, aarch64-apple-darwin, x86_64-pc-windows-gnu, ...)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
exe=fledge; [ -n "$win" ] && exe=fledge.exe
bin=${1:-$root/target/release/$exe}
out=${2:-$root/dist}
target=${3:-$(rustc -vV | sed -n 's/^host: //p')}
[ -f "$bin" ] || { echo "dist: no binary at $bin (cargo build --release first)" >&2; exit 1; }
case "$target" in *windows*) exe=fledge.exe; win=1 ;; *) exe=fledge ;; esac
name=fledge-$target
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
cp "$bin" "$stage/$name/$exe"
chmod 755 "$stage/$name/$exe"
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES" "$root/README.md" "$stage/$name/"
[ -f "$root/CHANGELOG.md" ] && cp "$root/CHANGELOG.md" "$stage/$name/"
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | awk '{print $1}'; }
if [ -n "$win" ]; then
    file=$name.zip
    rm -f "$out/$file"
    (cd "$stage" && python3 -m zipfile -c "$out/$file" "$name")
else
    file=$name.tar.gz
    # no extended attributes or owner names from the build machine (macOS tar adds ._ files otherwise)
    (cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$out/$file" "$name")
fi
echo "$(sha256 "$out/$file")  $file" > "$out/$file.sha256"
echo "$out/$file"
