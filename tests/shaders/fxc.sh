#!/bin/bash
# The HLSL for Direct3D 11 and 9 (--target hlsl50 and hlsl30) of the shader samples, compiled by FXC (D3DCompile of
# d3dcompiler_47.dll, in every Windows), and run: Direct3D 11 on WARP, Direct3D 9 where the machine has it. The results
# must agree with the CPU (tests/shaders/gpu.py, host/d3dold.cpp).
# CI runs it on Windows as a step of its own, not from tests/run.sh.
# D3DOLD=PATH: a host that is built already, or a script that starts it in wine.
# Usage: tests/shaders/fxc.sh [path to fledge]
cd "$(dirname "$0")/../.." || exit 1
fledge=${1:-target/release/fledge}
bad=0
fail() { echo "FAIL $*"; bad=1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
host=${D3DOLD:-}
if [ -z "$host" ]; then
    host=$dir/d3dold.exe
    ${CXX:-g++} -std=c++17 -O1 tests/shaders/host/d3dold.cpp -static -o "$host" -ld3d11 -ld3d9 -ld3dcompiler_47 -luser32 >"$dir/log" 2>&1 ||
        { echo "FAIL d3dold does not build: $(head -c 3000 "$dir/log")"; exit 1; }
fi
n=0
for f in tests/shaders/*.fdg; do
    s=$(basename "$f" .fdg)
    sms=50
    case $s in quad | oldmath) sms="50 30" ;; esac
    ! grep -q '^// not in shader model 5' "$f" || continue
    for sm in $sms; do
        "$fledge" shader "$f" --target "hlsl$sm" -o "$dir/$s.$sm.hlsl" >"$dir/log" 2>&1 || { fail "shader $s hlsl$sm: $(head -c 600 "$dir/log")"; continue; }
        # the first lines say how to compile each entry point: `// lit: fxc /T cs_5_0 /E lit_`
        tr -d '\r' <"$dir/$s.$sm.hlsl" | sed -n 's|^// [a-z_0-9A-Z]*: fxc /T [a-z0-9_]* /E ||p' >"$dir/names"
        tr -d '\r' <"$dir/$s.$sm.hlsl" | sed -n 's|^// [a-z_0-9A-Z]*: fxc /T \([a-z0-9_]*\) /E .*|\1|p' >"$dir/profiles"
        [ -s "$dir/names" ] || fail "no entry points in the HLSL of $s"
        while read -r profile e; do
            profiles=$profile
            # what the simple samples use is also in shader model 4.0, which the first Direct3D 11 programs ask for
            case $s-$profile in quad-?s_5_0) profiles="$profile ${profile%5_0}4_0" ;; esac
            for p in $profiles; do
                if "$host" compile "$dir/$s.$sm.hlsl" "$p" "$e" >"$dir/log" 2>&1 </dev/null; then
                    n=$((n + 1))
                else
                    fail "fxc $s $p $e: $(head -c 1500 "$dir/log")"
                fi
            done
        done < <(paste -d ' ' "$dir/profiles" "$dir/names")
        if [ -f "tests/shaders/$s.gpu" ]; then
            python3 tests/shaders/gpu.py "$fledge" "$host" "tests/shaders/$s.fdg" "$dir" "$sm" </dev/null || fail "Direct3D $s hlsl$sm"
        fi
    done
done
echo "fxc compiled $n entry points"
[ $bad = 0 ] && echo "fxc ok"
exit $bad
