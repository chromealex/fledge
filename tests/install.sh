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
    MINGW* | MSYS* | CYGWIN*)
       # A valid checksum and a wrong architecture: fail before replacing an installation.
       python3 - "$fledge" "$out/wrong.zip" <<'PYTHON' || exit 1
import hashlib, pathlib, struct, sys, zipfile
exe = bytearray(pathlib.Path(sys.argv[1]).read_bytes())
off, = struct.unpack_from("<I", exe, 0x3c)
machine, = struct.unpack_from("<H", exe, off + 4)
struct.pack_into("<H", exe, off + 4, {0xaa64: 0x8664, 0x8664: 0xaa64}[machine])
with zipfile.ZipFile(sys.argv[2], "w") as a:
    a.writestr("fledge.exe", exe)
pathlib.Path(sys.argv[2] + ".sha256").write_text(hashlib.sha256(pathlib.Path(sys.argv[2]).read_bytes()).hexdigest())
PYTHON
       ps=powershell; command -v powershell >/dev/null || ps=pwsh
       mkdir -p "$out/p/bin"; echo original > "$out/p/bin/fledge.exe"
       if FLEDGE_NO_MODIFY_PATH=1 "$ps" -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w install.ps1)" \
           -Prefix "$(cygpath -w "$out/p")" -Archive "$(cygpath -w "$out/wrong.zip")" >"$out/log" 2>&1; then
           echo "FAIL install.ps1 took an executable of the wrong architecture"; exit 1
       fi
       grep -q 'not native' "$out/log" && grep -qx original "$out/p/bin/fledge.exe" || { echo "FAIL install.ps1: $(cat "$out/log")"; exit 1; } ;;
    *) if FLEDGE_INSTALL="$out/p" sh install.sh --archive "$out/bad" >"$out/log" 2>&1; then echo "FAIL install.sh took a damaged archive"; exit 1; fi
       grep -q "checksum mismatch" "$out/log" || { echo "FAIL install.sh: $(cat "$out/log")"; exit 1; } ;;
esac
bash tools/install_check.sh "$a" || { echo "FAIL tools/install_check.sh"; exit 1; }
# the archive for C and C++ programs: its example builds from its files alone
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
a=$(bash tools/dist.sh --embed "$lib" "$out") || { echo "FAIL tools/dist.sh --embed"; exit 1; }
bash tools/embed_check.sh "$a" || { echo "FAIL tools/embed_check.sh"; exit 1; }
