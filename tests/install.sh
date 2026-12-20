#!/bin/bash
# Release archive and installers: tools/dist.sh packs the compiler, install.sh (install.ps1 on Windows) installs it
# into a fresh folder, and a hello-world project outside the repository runs, tests and builds (tools/install_check.sh).
# Usage: tests/install.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
[ -f "$fledge" ] || [ -f "$fledge.exe" ] || { echo "FAIL no $fledge"; exit 1; }
[ -f "$fledge.exe" ] && fledge=$fledge.exe
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
a=$(bash tools/dist.sh "$fledge" "$out") || { echo "FAIL tools/dist.sh"; exit 1; }
[ -f "$a.sha256" ] || { echo "FAIL no checksum next to $a"; exit 1; }
# a damaged archive is refused
cp "$a" "$out/bad"; printf 'x' >> "$out/bad"; cp "$a.sha256" "$out/bad.sha256"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) ;;
    *) if FLEDGE_INSTALL="$out/p" sh install.sh --archive "$out/bad" >"$out/log" 2>&1; then echo "FAIL install.sh took a damaged archive"; exit 1; fi
       grep -q "checksum mismatch" "$out/log" || { echo "FAIL install.sh: $(cat "$out/log")"; exit 1; } ;;
esac
bash tools/install_check.sh "$a" || { echo "FAIL tools/install_check.sh"; exit 1; }
# the archive for C and C++ programs: its example builds from its files alone
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
a=$(bash tools/dist.sh --embed "$lib" "$out") || { echo "FAIL tools/dist.sh --embed"; exit 1; }
bash tools/embed_check.sh "$a" || { echo "FAIL tools/embed_check.sh"; exit 1; }
