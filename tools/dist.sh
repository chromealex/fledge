#!/bin/bash
# Packs a built compiler into a release archive: fledge-TARGET.tar.gz (fledge-TARGET.zip on Windows) and its .sha256.
# The binary carries the runtime, the C of the standard modules and the spec pages, so the archive holds only
# the binary, fledge-interp from beside it (`fledge run --interpret` becomes it, src/lite.rs; not on Windows), LICENSE, THIRD-PARTY-NOTICES, README.md, CHANGELOG.md and skills/fledge, in a folder fledge-TARGET.
# Usage: tools/dist.sh [BINARY] [OUT_DIR] [TARGET]
#        tools/dist.sh --embed [LIBRARY] [OUT_DIR] [TARGET]
# --embed packs fledge-embed-TARGET instead, to run Fledge inside a C or C++ program (EXPERIMENTAL): libfledge.a without
# debug data, fledge.h, host.c (a full example), fledge_bind.py, EMBED.txt with the link line of the system, and the licences.
#   BINARY   default target/release/fledge (fledge.exe on Windows)
#   LIBRARY  default target/release/libfledge.a
#   OUT_DIR  default dist
#   TARGET   default from rustc -vV (x86_64-unknown-linux-gnu, aarch64-apple-darwin, x86_64-pc-windows-gnu, ...)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
exe=fledge; [ -n "$win" ] && exe=fledge.exe
embed=; [ "${1:-}" = --embed ] && { embed=1; shift; exe=libfledge.a; }
bin=${1:-$root/target/release/$exe}
out=${2:-$root/dist}
target=${3:-$(rustc -vV | sed -n 's/^host: //p')}
[ -f "$bin" ] || { echo "dist: no file at $bin (cargo build --release first)" >&2; exit 1; }
case "$target" in *windows*) exe=fledge.exe; win=1 ;; *) exe=fledge ;; esac
[ -n "$embed" ] && exe=libfledge.a
name=fledge-${embed:+embed-}$target
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
if [ -n "$embed" ]; then bash "$root/tools/embed_lib.sh" "$bin" "$stage/$name/$exe"; else cp "$bin" "$stage/$name/$exe"; fi
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES" "$stage/$name/"
if [ -n "$embed" ]; then
    # the system libraries that the Rust standard library and the runtime need
    case "$target" in
        *windows*) libs="-lm -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" out_exe=host.exe note="Use MinGW-w64 gcc on x64, or MSYS2 CLANGARM64 on ARM64. The library does not link with MSVC." ;;
        *linux*) libs="-lm -lpthread -ldl" out_exe=host note="Needs glibc 2.34 or newer." ;;
        *) libs="-lm" out_exe=host note="cc comes with the Xcode command line tools." ;;
    esac
    # without debug data and the LLVM bitcode that rustc keeps beside the machine code (two thirds of a dist build);
    # the symbols stay, the linker needs them
    case "$target" in
        aarch64-*-windows-*)
            # Some Rust COFF members cannot be rewritten by llvm-objcopy.
            # Work on a second file so the original archive stays usable.
            if llvm-objcopy --strip-debug --remove-section .llvmbc --remove-section .llvmcmd "$stage/$name/$exe" "$stage/stripped.a"; then
                mv "$stage/stripped.a" "$stage/$name/$exe"
            else
                echo "dist: llvm-objcopy could not strip libfledge.a, keeping the original archive" >&2
            fi ;;
        *) strip -S "$stage/$name/$exe" ;;
    esac
    case "$target" in
        *apple*)
            rust=$(rustc --print sysroot)
            DYLD_FALLBACK_LIBRARY_PATH=$rust/lib "$rust/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/rust-objcopy" \
                --remove-section __LLVM,__bitcode --remove-section __LLVM,__cmdline "$stage/$name/$exe" ||
                echo "dist: no working rust-objcopy, so libfledge.a keeps its LLVM bitcode (it is larger, nothing else)" >&2 ;;
        aarch64-*-windows-*) ;;
        *) objcopy --remove-section .llvmbc --remove-section .llvmcmd "$stage/$name/$exe" ;;
    esac
    chmod 644 "$stage/$name/$exe"
    cp "$root/include/fledge.h" "$root/examples/embed/host.c" "$root/tools/fledge_bind.py" "$stage/$name/"
    cat > "$stage/$name/EMBED.txt" <<EOF
Fledge $(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1) inside a C or C++ program, for $target

EXPERIMENTAL: functions and types of fledge.h may change in any release.

Build the example in this folder:

    cc -O2 host.c libfledge.a $libs -o $out_exe

$note
The guide: \`fledge spec embedding\`, or
https://github.com/chromealex/fledge/blob/main/spec/embedding.md
A program with this library contains Fledge and the work of others: keep LICENSE and THIRD-PARTY-NOTICES with it, all parts.
EOF
else
    chmod 755 "$stage/$name/$exe"
    if [ -z "$win" ]; then
        interp=$(dirname "$bin")/fledge-interp
        [ -f "$interp" ] || { echo "dist: no file at $interp (cargo build --release makes both)" >&2; exit 1; }
        cp "$interp" "$stage/$name/"
        chmod 755 "$stage/$name/fledge-interp"
    fi
    cp "$root/README.md" "$stage/$name/"
    mkdir "$stage/$name/skills" && cp -R "$root/skills/fledge" "$stage/$name/skills/" # README.md tells agents to copy it
    [ -f "$root/CHANGELOG.md" ] && cp "$root/CHANGELOG.md" "$stage/$name/"
fi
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
