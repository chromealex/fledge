#!/bin/bash
# The HLSL of every shader sample, compiled by the real DXC of the Windows SDK with the options that
# the HLSL names, which tests/shaders.sh cannot do elsewhere: glslang has no 16-bit buffers, ray queries,
# mesh shaders or int64_t. A missing dxc is a failure, not a skip. Then the f16, ray query, mesh, logic, uniform array, rewrite, loop and name samples run on
# WARP and must agree with the CPU (tests/shaders/gpu.py); where WARP lacks a feature it says `compiled, not run`.
# CI runs it on Windows as a step of its own, not from tests/run.sh. DXC=PATH gives another dxc.
# Usage: tests/shaders/dxc.sh [path to fledge]
cd "$(dirname "$0")/../.." || exit 1
fledge=${1:-target/release/fledge}
bad=0
fail() { echo "FAIL $*"; bad=1; }
kits="/c/Program Files (x86)/Windows Kits/10"
arch=x64
if gcc -dumpmachine | grep -q '^aarch64-'; then arch=arm64; fi
dxc=${DXC:-$(ls "$kits"/bin/10.*/"$arch"/dxc.exe 2>/dev/null | sort -V | tail -1)}
[ -n "$dxc" ] && [ -x "$dxc" ] || { echo "FAIL dxc.sh: no dxc.exe in the Windows SDK"; exit 1; }
echo "$dxc: $("$dxc" --version 2>&1 | head -1)"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
n=0
for f in tests/shaders/*.fdg; do
    s=$(basename "$f" .fdg)
    ! grep -q '^// not in HLSL' "$f" || continue
    out=$("$fledge" shader "$f" --target hlsl -o "$dir/$s.hlsl") || { fail "shader $s: $out"; continue; }
    # the first lines say how to compile each entry point: `// lit: dxc -HV 2018 -T cs_6_0 -E lit_`
    tr -d '\r' <"$dir/$s.hlsl" | sed -n 's|^// \([a-z_0-9A-Z]*\): dxc |\1 |p' >"$dir/entries"
    [ -s "$dir/entries" ] || fail "no entry points in the HLSL of $s"
    while read -r e opts; do
        # the options with - and not /, which Git Bash would take for a path
        if "$dxc" -nologo $opts -Fo "$dir/$s.$e.dxil" "$dir/$s.hlsl" >"$dir/log" 2>&1; then
            n=$((n + 1))
        else
            fail "dxc $s $e: $(head -c 1500 "$dir/log")"
        fi
    done <"$dir/entries"
done
echo "dxc compiled $n entry points"

# the host, with the MSVC of the runner
vs=$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -property installationPath | tr -d '\r')
printf '@call "%s\\VC\\Auxiliary\\Build\\vcvarsall.bat" %s >nul\r\n@cd /d "%s"\r\n@cl /nologo /std:c++17 /EHsc /O2 "%s" d3d12.lib dxgi.lib\r\n' \
    "$vs" "$arch" "$(cygpath -w "$dir")" "$(cygpath -wa tests/shaders/host/d3d12run.cpp)" >"$dir/build.bat"
cmd //c "$(cygpath -w "$dir/build.bat")" >"$dir/log" 2>&1 || fail "d3d12run does not build: $(head -c 3000 "$dir/log")"
if [ -f "$dir/d3d12run.exe" ]; then
    for s in half rayquery mesh logic uniforms fixed bigbuffer culldraws loops samename tables tablefrag; do
        python3 tests/shaders/gpu.py "$fledge" "$dir/d3d12run.exe" tests/shaders/$s.fdg "$dir" "$dxc" || fail "d3d12 $s"
    done
fi
[ $bad = 0 ] && echo "dxc ok"
exit $bad
