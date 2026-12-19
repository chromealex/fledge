#!/bin/bash
# The HLSL of every shader sample, compiled by the real DXC of the Windows SDK (shader model 6.5,
# -enable-16bit-types), which tests/shaders.sh cannot do elsewhere: glslang has no 16-bit buffers, ray queries,
# mesh shaders or int64_t. A missing dxc is a failure, not a skip. Then the f16, ray query, mesh and uniform array samples run on
# WARP and must agree with the CPU (tests/shaders/gpu.py); where WARP lacks a feature it says `compiled, not run`.
# CI runs it on windows-x64 as a step of its own, not from tests/run.sh. DXC=PATH gives another dxc.
# Usage: tests/shaders/dxc.sh [path to fledge]
cd "$(dirname "$0")/../.." || exit 1
fledge=${1:-target/release/fledge}
bad=0
fail() { echo "FAIL $*"; bad=1; }
kits="/c/Program Files (x86)/Windows Kits/10"
dxc=${DXC:-$(ls "$kits"/bin/10.*/x64/dxc.exe 2>/dev/null | sort -V | tail -1)}
[ -n "$dxc" ] && [ -x "$dxc" ] || { echo "FAIL dxc.sh: no dxc.exe in the Windows SDK"; exit 1; }
echo "$dxc: $("$dxc" --version 2>&1 | head -1)"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
n=0
for f in tests/shaders/*.fdg; do
    s=$(basename "$f" .fdg)
    out=$("$fledge" shader "$f" --target hlsl -o "$dir/$s.hlsl") || { fail "shader $s: $out"; continue; }
    # every entry point with its stage, in a file so that `fail` stays in this shell
    tr -d '\r' <"$f" | awk '/^@(vertex|fragment|compute|mesh)/ { s = $1; getline; sub(/\(.*/, "", $2); print s, $2 }' >"$dir/entries"
    while read -r st e; do
        case $st in @vertex) p=vs ;; @fragment) p=ps ;; @mesh*) p=ms ;; *) p=cs ;; esac
        # the options with - and not /, which Git Bash would take for a path
        if "$dxc" -nologo -T ${p}_6_5 -E "$e" -enable-16bit-types -Fo "$dir/$s.$e.dxil" "$dir/$s.hlsl" >"$dir/log" 2>&1; then
            n=$((n + 1))
        else
            fail "dxc $s $e: $(head -c 1500 "$dir/log")"
        fi
    done <"$dir/entries"
done
echo "dxc compiled $n entry points"

# the host, with the MSVC of the runner
vs=$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -property installationPath | tr -d '\r')
printf '@call "%s\\VC\\Auxiliary\\Build\\vcvars64.bat" >nul\r\n@cd /d "%s"\r\n@cl /nologo /std:c++17 /EHsc /O2 "%s" d3d12.lib dxgi.lib\r\n' \
    "$vs" "$(cygpath -w "$dir")" "$(cygpath -wa tests/shaders/host/d3d12run.cpp)" >"$dir/build.bat"
cmd //c "$(cygpath -w "$dir/build.bat")" >"$dir/log" 2>&1 || fail "d3d12run does not build: $(head -c 3000 "$dir/log")"
if [ -f "$dir/d3d12run.exe" ]; then
    for s in half rayquery mesh uniforms; do
        python3 tests/shaders/gpu.py "$fledge" "$dir/d3d12run.exe" tests/shaders/$s.fdg "$dir" "$dxc" || fail "d3d12 $s"
    done
fi
[ $bad = 0 ] && echo "dxc ok"
exit $bad
