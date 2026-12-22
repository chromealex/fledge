#!/bin/bash
# Windows CI: the C libraries that tests/data.sh, net.sh, zip_files.sh, fs_links.sh and registry.sh use (libzip,
# libsodium, libpq), copied with the DLLs they load into one folder on PATH, and the PostgreSQL server programs.
# Usage: tools/win_test_libs.sh [MSYS2 folder]   (none: the MSYS2 of the clang on PATH, as on Windows ARM64)
# Only DLLs go on PATH, not the whole MSYS2 bin folder, so that its programs do not hide those of the runner.
set -e
if [ -n "$1" ]; then
    case "$(uname -m)" in aarch64 | arm64) sys=clangarm64 ;; *) sys=ucrt64 ;; esac
    bin=$(cygpath -u "$1")/$sys/bin
else
    bin=$(dirname "$(command -v aarch64-w64-mingw32-clang || command -v clang)")
fi
out=${RUNNER_TEMP:-/tmp}/fledge-clibs
mkdir -p "$out"
dump=$(command -v objdump || command -v llvm-objdump)
# copy FILE of $bin, and the DLLs of $bin that it loads
copy() {
    [ -f "$out/$1" ] && return
    cp "$bin/$1" "$out/$1"
    local d
    for d in $("$dump" -p "$bin/$1" | sed -n 's/^[[:space:]]*DLL Name: //p' | tr -d '\r'); do
        [ -f "$bin/$d" ] && copy "$d"
    done
    return 0
}
for lib in zip sodium pq; do
    # MSYS2 names some DLLs with a version (libsodium-26.dll); Fledge looks for libNAME.dll first
    f=$(cd "$bin" && ls "lib$lib.dll" lib$lib-[0-9]*.dll 2>/dev/null | head -1)
    [ -n "$f" ] || { echo "win_test_libs: no lib$lib DLL in $bin"; continue; }
    copy "$f"
    [ "$f" = "lib$lib.dll" ] || cp "$out/$f" "$out/lib$lib.dll"
done
ls "$out"
cygpath -w "$out" >> "$GITHUB_PATH"
# the PostgreSQL of the x64 image (not on PATH there); on ARM64 the one of MSYS2 is on PATH already
if [ -n "$PGBIN" ] && [ -x "$(cygpath -u "$PGBIN")/pg_ctl.exe" ] && ! command -v pg_ctl >/dev/null; then
    echo "$PGBIN" >> "$GITHUB_PATH"
fi
echo "PostgreSQL server programs: $(command -v pg_ctl || echo "${PGBIN:-none}")"
