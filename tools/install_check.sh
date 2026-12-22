#!/bin/bash
# Installs Fledge from an archive (or a release) with install.sh / install.ps1 into a fresh folder, then runs a
# hello-world project from a folder outside the repository: fledge FILE, run, test, check, build, build --release.
# Usage: tools/install_check.sh ARCHIVE        archive made by tools/dist.sh, with ARCHIVE.sha256 next to it
#        tools/install_check.sh --release V    the published release V (or latest) from GitHub
# Prints "install check passed" at the end.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
prefix=$work/prefix
fail() { echo "FAIL $*"; exit 1; }

unset FLEDGE_INSTALL FLEDGE_VERSION FLEDGE_INSTALL_ARCHIVE FLEDGE_INSTALL_SHA256
if [ "${1:-}" = --release ]; then
    export FLEDGE_VERSION=${2:-latest}
else
    [ -f "${1:-}" ] || fail "usage: tools/install_check.sh ARCHIVE | --release VERSION"
    export FLEDGE_INSTALL_ARCHIVE=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
fi
export FLEDGE_INSTALL=$prefix
if [ -n "$win" ]; then
    [ -n "${FLEDGE_INSTALL_ARCHIVE:-}" ] && FLEDGE_INSTALL_ARCHIVE=$(cygpath -w "$FLEDGE_INSTALL_ARCHIVE")
    FLEDGE_INSTALL=$(cygpath -w "$prefix")
    ps=powershell; command -v powershell >/dev/null || ps=pwsh # Windows PowerShell 5.1, what users have
    FLEDGE_NO_MODIFY_PATH=1 "$ps" -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$root/install.ps1")" | tee "$work/install.log"
    fledge=$prefix/bin/fledge.exe
else
    sh "$root/install.sh" | tee "$work/install.log"
    fledge=$prefix/bin/fledge
fi
[ -x "$fledge" ] || fail "no $fledge after install"
[ -n "$win" ] || [ -x "$prefix/libexec/fledge-interp" ] || fail "no $prefix/libexec/fledge-interp after install"
grep -q "Installed fledge" "$work/install.log" || fail "install did not report the version"

# the version the binary reports is the one of Cargo.toml
want=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
case "${FLEDGE_VERSION:-latest}" in latest) ;; *) want=${FLEDGE_VERSION#v} ;; esac
v=$("$fledge" --version)
case "$v" in "fledge $want"*) ;; *) fail "--version printed '$v', expected fledge $want" ;; esac
[ "$("$fledge" -V)" = "$v" ] || fail "-V differs from --version"
echo "version: $v"

# a project outside the repository: the binary must not need any file of it
proj=$work/hello
mkdir -p "$proj"
cat > "$proj/greet.fdg" <<'EOF'
fn greet(name: str) -> str {
	return $"Hello, {name}!"
}
EOF
cat > "$proj/hello.fdg" <<'EOF'
use greet
use json

struct P {
	x: int
	y: int
}

fn main() {
	print(greet.greet("Fledge"))
	print(json.write(P { x: 1, y: 2 }))
}

test "greet" {
	assert greet.greet("a") == "Hello, a!"
}
EOF
cd "$proj"
exp=$(printf 'Hello, Fledge!\n{"x":1,"y":2}')
norm() { tr -d '\r'; }
out=$("$fledge" hello.fdg | norm) || fail "fledge hello.fdg"
[ "$out" = "$exp" ] || fail "fledge hello.fdg printed: $out"
out=$("$fledge" run hello.fdg | norm) || fail "fledge run"
[ "$out" = "$exp" ] || fail "fledge run printed: $out"
out=$("$fledge" run --interpret hello.fdg | norm) || fail "fledge run --interpret"
[ "$out" = "$exp" ] || fail "fledge run --interpret printed: $out"
"$fledge" check hello.fdg > check.json || fail "fledge check: $(cat check.json)"
"$fledge" test hello.fdg > test.json || fail "fledge test: $(cat test.json)"
grep -q '"passed": *1' test.json || grep -q '"passed":1' test.json || fail "fledge test report: $(cat test.json)"
"$fledge" spec > spec.md && grep -q "language reference" spec.md || fail "fledge spec"
"$fledge" spec json | grep -q json || fail "fledge spec json"
exe=; [ -n "$win" ] && exe=.exe
"$fledge" build hello.fdg -o fast || fail "fledge build"
out=$(./fast$exe | norm) || fail "./fast"
[ "$out" = "$exp" ] || fail "fast build printed: $out"
"$fledge" build --release hello.fdg -o rel || fail "fledge build --release"
out=$(./rel$exe | norm) || fail "./rel"
[ "$out" = "$exp" ] || fail "release build printed: $out"
if [ -n "$win" ]; then
    # A successful run by itself does not distinguish native ARM64 and emulated x64.
    case "$(gcc -dumpmachine)" in
        aarch64-*) machine=ARM64; target=aarch64-pc-windows-gnullvm ;;
        x86_64-*) machine=X64; target=x86_64-pc-windows-gnu ;;
        *) fail "unexpected target of gcc" ;;
    esac
    [ "${RUNNER_ARCH:-$machine}" = "$machine" ] || fail "compiler and runner architectures differ"
    grep -q "Fledge: fledge-$target from" "$work/install.log" || fail "installer chose another architecture"
    python "$root/tools/windows_pe.py" "$machine" "$fledge" fast.exe rel.exe
fi
echo "install check passed"
