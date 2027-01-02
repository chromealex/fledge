#!/bin/bash
# Shaders (spec/shaders.md). Every sample in tests/shaders checks, runs the same on the CPU in all modes, and
# gives valid code for every target: MSL (xcrun metal), WGSL (naga), SPIR-V (spirv-val), HLSL (glslang's HLSL
# front end), GLSL ES (glslangValidator); a validator that is not installed is skipped. Render samples also
# draw with WebGL2 in a headless Chromium when one is there (tests/shaders/webgl.py). On macOS each sample with a NAME.gpu file runs on
# the GPU through Metal and must agree with the CPU (tests/shaders/gpu.py). Then the errors of shader code.
# Usage: tests/shaders.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
here=$(cd "$(dirname "$0")/shaders" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
have() { command -v "$1" >/dev/null 2>&1; }
naga=$(command -v naga || ls "$HOME/.cargo/bin/naga" 2>/dev/null)
metal=0
xcrun -f metal >/dev/null 2>&1 && metal=1
# a Chromium for WebGL2: FLEDGE_BROWSER, or the headless shell that Playwright keeps
browser=${FLEDGE_BROWSER:-$(ls "$HOME"/Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell "$HOME"/.cache/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell 2>/dev/null | tail -1)}
[ $metal = 1 ] || echo "SKIP Metal compiler and GPU runs: no xcrun metal"
[ -n "$naga" ] || echo "SKIP WGSL check: no naga"
[ -n "$browser" ] || echo "SKIP WebGL2: no headless Chromium (FLEDGE_BROWSER)"
have spirv-val || echo "SKIP SPIR-V check: no spirv-val"
have glslangValidator || echo "SKIP HLSL and GLSL ES checks: no glslangValidator"
if [ $metal = 1 ]; then
    clang -fobjc-arc -O2 "$here/host/metalrun.m" -framework Metal -framework Foundation -o "$dir/metalrun" || fail "metalrun does not build"
    echo "GPU: $("$dir/metalrun" --device)"
fi
# Linux: compute samples also run through Vulkan (tests/shaders/host/vkrun.c), on lavapipe where there is no GPU
vulkan=0
if [ "$(uname -s)" = Linux ]; then
    if [ -f /usr/include/vulkan/vulkan.h ] && cc -O2 "$here/host/vkrun.c" -lvulkan -o "$dir/vkrun" 2>"$dir/log"; then
        vulkan=1
        lvp=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json 2>/dev/null | head -1)
        [ -e /dev/dri ] || [ -z "$lvp" ] || export VK_DRIVER_FILES="$lvp" VK_ICD_FILENAMES="$lvp"
    else
        echo "SKIP shaders on Vulkan: no Vulkan headers and loader"
    fi
fi

for f in "$here"/*.fdg; do
    n=$(basename "$f" .fdg)
    out=$("$fledge" check "$f") || fail "check $n: $out"
    # a sample without tests only runs: `fledge test` refuses it (FDG0031)
    ! grep -q '^test ' "$f" || out=$("$fledge" test "$f") || fail "test $n: $out"
    "$fledge" run "$f" >"$dir/$n.run" 2>&1 || fail "run $n: $(head -c 400 "$dir/$n.run")"
    "$fledge" run --interpret "$f" >"$dir/$n.int" 2>&1 || fail "run --interpret $n: $(head -c 400 "$dir/$n.int")"
    cmp -s "$dir/$n.run" "$dir/$n.int" || fail "run --interpret $n: output differs from run: $(diff "$dir/$n.run" "$dir/$n.int" | head -4)"
    if "$fledge" build "$f" -o "$dir/$n.bin" >"$dir/log" 2>&1; then
        "$dir/$n.bin" >"$dir/$n.out" 2>&1 && cmp -s "$dir/$n.run" "$dir/$n.out" || fail "build $n: output differs from run: $(diff "$dir/$n.run" "$dir/$n.out" | head -4)"
    else
        fail "build $n: $(head -c 400 "$dir/log")"
    fi
    # a line `// not in WGSL` marks a sample that WGSL cannot have (64-bit integers); it must fail
    # (`// not in HLSL` and `// not in SPIR-V` are the same)
    nowgsl=0
    grep -q '^// not in WGSL' "$f" && nowgsl=1
    for t in msl:metal wgsl:wgsl spirv:spv hlsl:hlsl; do
        case ${t%%:*} in wgsl) lang=WGSL ;; spirv) lang=SPIR-V ;; hlsl) lang=HLSL ;; *) lang=MSL ;; esac
        if grep -q "^// not in $lang" "$f"; then
            "$fledge" shader "$f" --target "${t%%:*}" >"$dir/log" 2>&1 && fail "shader $n ${t%%:*}: $lang should refuse it"
            grep -q '"FDG0023"' "$dir/log" || fail "shader $n ${t%%:*}: not FDG0023: $(head -c 400 "$dir/log")"
            continue
        fi
        out=$("$fledge" shader "$f" --target "${t%%:*}" -o "$dir/$n.${t##*:}") || fail "shader $n ${t%%:*}: $(echo "$out" | head -c 600)"
    done
    # HLSL for Direct3D 11: a line `// not in shader model 5` is the same. tests/shaders/fxc.sh compiles it on Windows
    if "$fledge" shader "$f" --target hlsl50 -o "$dir/$n.50.hlsl" >"$dir/log" 2>&1; then
        ! grep -q '^// not in shader model 5' "$f" || fail "shader $n hlsl50: it should refuse it"
        ! grep -n 'LOC[0-9]\|nagaSampler\|space[0-9]' "$dir/$n.50.hlsl" || fail "shader $n hlsl50: not what Direct3D 11 takes"
    else
        grep -q '^// not in shader model 5' "$f" && grep -q '"FDG0023"' "$dir/log" || fail "shader $n hlsl50: $(head -c 400 "$dir/log")"
    fi
    ! grep -n 'stage_in\]\].*stage_in\]\]' "$dir/$n.metal" || fail "shader $n msl: Metal has one [[stage_in]] for an entry point"
    if [ $metal = 1 ]; then
        xcrun metal -c "$dir/$n.metal" -o "$dir/$n.air" 2>"$dir/log" || fail "xcrun metal $n: $(head -c 600 "$dir/log")"
    fi
    if [ -n "$naga" ] && [ $nowgsl = 0 ]; then
        "$naga" "$dir/$n.wgsl" >"$dir/log" 2>&1 || fail "naga $n: $(head -c 600 "$dir/log")"
    fi
    if have spirv-val && [ -f "$dir/$n.spv" ]; then
        spirv-val "$dir/$n.spv" >"$dir/log" 2>&1 || fail "spirv-val $n: $(head -c 600 "$dir/log")"
    fi
    # glslang's HLSL front end has no int64_t, RayQuery or mesh shaders, which the samples `// not in WGSL` use; DXC takes them
    # nor (T[4])0 with a struct T, nor the Load<half> of a 16-bit buffer (tests/shaders/dxc.sh checks those on Windows)
    if have glslangValidator && [ $nowgsl = 0 ] && ! grep -q 'Load<half\|(S[0-9]*_[A-Za-z_0-9]*\[[0-9]*\])0' "$dir/$n.hlsl"; then
        # every entry point, with its stage
        awk '/^@(vertex|fragment|compute)/ { s = $1; getline; sub(/\(.*/, "", $2); print s, $2 }' "$f" | while read -r s e; do
            case $s in @vertex) st=vert ;; @fragment) st=frag ;; *) st=comp ;; esac
            glslangValidator -D -V -S $st -e "$e" "$dir/$n.hlsl" -o "$dir/$n.$e.spv" >"$dir/log" 2>&1 || echo "FAIL glslang $n $e: $(head -c 600 "$dir/log")"
        done >"$dir/hlsl.log"
        [ -s "$dir/hlsl.log" ] && fail "$(cat "$dir/hlsl.log")"
    fi
    # GLSL ES of each entry point (3.00 where it fits, else 3.10), checked by glslangValidator. A line
    # `// not in GLSL ES: NAME ...` lists entry points that GLSL ES cannot have; they must fail.
    if have glslangValidator; then
        skip=$(sed -n 's|^// not in GLSL ES: ||p' "$f")
        awk '/^@(vertex|fragment|compute|mesh)/ { s = $1; getline; sub(/\(.*/, "", $2); print s, $2 }' "$f" | while read -r s e; do
            case " $skip " in
                *" $e "*)
                    "$fledge" shader "$f" --target glsl --entry "$e" >/dev/null 2>&1 && echo "FAIL glsl $n $e: GLSL ES should refuse it"
                    continue
                    ;;
            esac
            case $s in @vertex) st=vert ;; @fragment) st=frag ;; *) st=comp ;; esac
            "$fledge" shader "$f" --target glsl --entry "$e" -o "$dir/$n.$e.$st" >"$dir/log" 2>&1 || { echo "FAIL shader $n glsl $e: $(head -c 600 "$dir/log")"; continue; }
            glslangValidator "$dir/$n.$e.$st" >"$dir/log" 2>&1 || echo "FAIL glslang $n $e (GLSL ES): $(head -c 600 "$dir/log")"
        done >"$dir/glsl.log"
        [ -s "$dir/glsl.log" ] && fail "$(cat "$dir/glsl.log")"
    fi
    if [ $vulkan = 1 ] && [ -f "$here/$n.gpu" ]; then
        python3 "$here/gpu.py" "$fledge" "$dir/vkrun" "$f" "$dir" || fail "gpu $n, Vulkan"
    fi
    if [ $metal = 1 ] && [ -f "$here/$n.gpu" ]; then
        python3 "$here/gpu.py" "$fledge" "$dir/metalrun" "$f" "$dir" || fail "gpu $n"
        # tables of textures also as GPUs with argument buffers of tier 1 take them: NAME_direct, bound as textures
        if grep -q '^table ' "$here/$n.gpu"; then
            METALRUN_DIRECT=1 python3 "$here/gpu.py" "$fledge" "$dir/metalrun" "$f" "$dir" || fail "gpu $n, tables bound as textures"
        fi
    fi
    # render samples also draw with WebGL2 in a headless Chromium, if there is one
    # (a sample that GLSL ES refuses is checked above to be refused)
    if [ -n "$browser" ] && grep -q '^render' "$here/$n.gpu" 2>/dev/null && ! grep -q "^// not in GLSL ES: .*" "$f"; then
        python3 "$here/webgl.py" "$fledge" "$browser" "$f" "$dir" || fail "webgl $n"
    fi
done

# the names and attributes of the one [[stage_in]] of an entry point, also without the Metal compiler
for want in 'int in__ \[\[user(locn1)\]\] \[\[flat\]\];' 'both(both_in in__ \[\[stage_in\]\])' 'alone(alone_in in___ \[\[stage_in\]\])' 'last(last_in_own in__ \[\[stage_in\]\])'; do
    grep -q "$want" "$dir/stageins.metal" || fail "stageins msl has no $want"
done

# Every reserved word of the targets (tests/shaders/words.txt) as a name, for the validators that are installed
if python3 -c "" 2>/dev/null; then
    targets=
    [ $metal = 1 ] && targets="$targets msl"
    [ -n "$naga" ] && targets="$targets wgsl"
    have spirv-val && targets="$targets spirv"
    have glslangValidator && targets="$targets hlsl glsl"
    if [ -n "$targets" ]; then
        out=$(PATH="$PATH:$HOME/.cargo/bin" python3 "$here/words.py" "$fledge" "$dir" $targets 2>&1) || fail "reserved words: $(echo "$out" | head -c 1200)"
        echo "$out" | tail -1
    fi
fi

# Fledge shaders together with hand-written MSL
if [ $metal = 1 ] && [ -z "${FLEDGE_TEST_NO_GPU:-}" ]; then
    bash "$here/handmsl/run.sh" "$fledge" "$dir/metalrun" "$dir" || fail "handmsl"
fi

# The ports of real shaders (bench/shaders/real): they check, are formatted, and give valid code for every target;
# on macOS with numpy, glslang, naga and SPIRV-Cross each runs on Metal at a small size and agrees with its original.
real="$here/../../bench/shaders/real"
for f in "$real"/ports/*.fdg; do
    n=real_$(basename "$f" .fdg)
    out=$("$fledge" check "$f") || fail "check $n: $out"
    cp "$f" "$dir/$n.fdg"; "$fledge" fmt "$dir/$n.fdg" >/dev/null; cmp -s "$f" "$dir/$n.fdg" || fail "fmt $n: not formatted"
    for t in msl:metal wgsl:wgsl spirv:spv hlsl:hlsl; do
        out=$("$fledge" shader "$f" --target "${t%%:*}" -o "$dir/$n.${t##*:}") || fail "shader $n ${t%%:*}: $(echo "$out" | head -c 600)"
    done
    [ $metal = 1 ] && { xcrun metal -c "$dir/$n.metal" -o "$dir/$n.air" 2>"$dir/log" || fail "xcrun metal $n: $(head -c 600 "$dir/log")"; }
    [ -n "$naga" ] && { "$naga" "$dir/$n.wgsl" >"$dir/log" 2>&1 || fail "naga $n: $(head -c 600 "$dir/log")"; }
    if have spirv-val; then spirv-val "$dir/$n.spv" >"$dir/log" 2>&1 || fail "spirv-val $n: $(head -c 600 "$dir/log")"; fi
done
lacks=
[ $metal = 1 ] || lacks="$lacks, Metal"
[ -n "$naga" ] || lacks="$lacks, naga"
for t in glslangValidator spirv-cross; do have $t || lacks="$lacks, $t"; done
python3 -c 'import importlib.util as u, sys; sys.exit(not u.find_spec("numpy"))' || lacks="$lacks, numpy"
if [ -n "$lacks" ]; then
    echo "SKIP real shaders against their originals: no ${lacks#, }"
else
    FLEDGE_BIN=$fledge python3 "$real/bench.py" --test >"$dir/real.log" 2>&1 || fail "real shaders on the GPU: $(tail -c 800 "$dir/real.log")"
    grep '^SKIP' "$dir/real.log"
fi

# Two files with a struct of the same name: swizzles of their fields find the struct of their own file
tw="$here/twofiles"
for mode in run "run --interpret"; do
    "$fledge" $mode "$tw/main.fdg" >"$dir/tw.out" 2>&1; cmp -s "$dir/tw.out" "$tw/want.txt" || fail "twofiles $mode: $(head -c 600 "$dir/tw.out")"
done
for mode in "" --release; do
    "$fledge" build $mode "$tw/main.fdg" -o "$dir/tw" >"$dir/log" 2>&1 && "$dir/tw" >"$dir/tw.out" 2>&1
    cmp -s "$dir/tw.out" "$tw/want.txt" || fail "twofiles build $mode: $(head -c 600 "$dir/log" "$dir/tw.out")"
done
"$fledge" test "$tw/main.fdg" | grep -q '"ok":true,"passed":2' || fail "twofiles test: $("$fledge" test "$tw/main.fdg" | head -c 600)"
# on the GPU too, each file has its own (tests/shaders/samename.fdg runs one)
mkdir -p "$dir/gpu2"
cp "$tw/other.fdg" "$dir/gpu2/"
cat >"$dir/gpu2/main.fdg" <<'F'
use other

struct Body {
    pos: vec3
    mass: float
}

@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, bs: [Body]) {
    bs[int(id.x)].pos.xz = vec2(1.0)
}

fn main() {
    print(other.spun().x)
}
F
out=$("$fledge" check "$dir/gpu2/main.fdg")
[ "$out" = '{"ok":true}' ] || fail "twofiles gpu: $out"

# Direct3D 11 and 12: a fragment shader that takes some values has the others too, so that the registers are the same
for t in hlsl hlsl50; do
    s=LOC
    [ $t = hlsl ] || s=TEXCOORD
    "$fledge" shader "$here/partvary.fdg" --target $t --entry part_fs -o "$dir/part.hlsl" >"$dir/log" 2>&1 || fail "$t partvary: $(head -c 400 "$dir/log")"
    [ "$(tr -d '\r' <"$dir/part.hlsl" | sed -n '/^struct FragmentInput/,/^}/s/.*: \(.*\);/\1/p' | tr '\n' ' ')" = "${s}0 ${s}1 ${s}2 ${s}3 SV_Position " ] || fail "$t partvary: $(sed -n '/^struct FragmentInput/,/^}/p' "$dir/part.hlsl")"
done

# HLSL for Direct3D 9: the registers and semantics that a program sets, and what shader model 3.0 lacks
for n in quad oldmath oldlanes; do
    "$fledge" shader "$here/$n.fdg" --target hlsl30 -o "$dir/$n.30.hlsl" >"$dir/log" 2>&1 || fail "hlsl30 $n: $(head -c 400 "$dir/log")"
done
"$fledge" shader "$here/oldloops.fdg" --target hlsl30 -o "$dir/oldloops.30.hlsl" >"$dir/log" 2>&1 || fail "hlsl30 oldloops: $(head -c 400 "$dir/log")"
# FXC gets loops with these wrong for shader model 3.0
grep -qE '^ *(break|continue);' "$dir/oldloops.30.hlsl" && fail "hlsl30 oldloops: a break or continue in the text"
for w in '// quad_vs: fxc /T vs_3_0 /E quad_vs' '// quad_vs: quad_vs_u is c0 to c16' '// quad_fs: quad_fs_a with quad_fs_near is s0' '// quad_fs: quad_fs_b with quad_fs_soft is s1' \
    'uniform float4 quad_fs_u[17] : register(c0);' 'sampler2D quad_fs_b : register(s1);' ' : POSITION;' 'float3 normal : TEXCOORD1;' ' : COLOR0;'; do
    grep -qF "$w" "$dir/quad.30.hlsl" || fail "hlsl30 quad: no $w"
done
for w in '// quad_vs: fxc /T vs_5_0 /E quad_vs' '// quad_fs: quad_fs_u is b0' '// quad_fs: quad_fs_b is t1' '// quad_fs: quad_fs_soft is s1' 'SamplerState quad_fs_soft : register(s1);' ' : TEXCOORD2;'; do
    grep -qF "$w" "$dir/quad.50.hlsl" || fail "hlsl50 quad: no $w"
done
# stores that do not go up in memory are alone in a loop (FXC loses some otherwise), the others are not
grep -qF '{ stores_units.Store(4+i_1*24, asuint(int(4))); }' "$dir/stores.50.hlsl" || fail "hlsl50 stores: no loop around units[i].hp = 4"
for w in 'left.Store(4+' 'right.Store(0+'; do
    grep -q "\[loop\].*{ stores_$w" "$dir/stores.50.hlsl" || fail "hlsl50 stores: no loop around $w, another buffer is written in between"
done
! grep -q '\[loop\]' "$dir/funcs.50.hlsl" || fail "hlsl50 funcs: a loop around a store that needs none"
old() {
    printf '%s\n' "$2" >"$dir/old.fdg"
    "$fledge" shader "$dir/old.fdg" --target "${3:-hlsl30}" >"$dir/log" 2>&1 && fail "hlsl30 took $1"
    grep -q '"FDG0023"' "$dir/log" && grep -q "$1" "$dir/log" || fail "hlsl30, $1: $(head -c 400 "$dir/log")"
}
old 'compute or mesh' '@compute(1)
fn f(x: [float]) {
	x[0] = 1.0
}'
old 'vertex_index' '@vertex
fn f(@builtin(vertex_index) i: int) -> vec4 {
	return vec4(float(i))
}'
old 'operators on bits' '@fragment
fn f(@location(0) x: float) -> vec4 {
	return vec4(float(int(x)<<2))
}'
old 'integers above 16777216' '@fragment
fn f(@location(0) x: float) -> vec4 {
	return vec4(float(int(x)*1103515245))
}'
old 'integers or bools in uniforms' '@fragment
fn f(k: int) -> vec4 {
	return vec4(float(k))
}'
old 'storage buffers' '@fragment
fn f(k: [float]) -> vec4 {
	return vec4(k[0])
}'
old 'two samplers' '@fragment
fn f(@location(0) uv: vec2, t: texture2d, a: sampler, b: sampler) -> vec4 {
	return sample(t, a, uv)+sample(t, b, uv)
}'
old 'depth textures' '@fragment
fn f(@location(0) uv: vec2, t: depth2d, s: sampler_cmp) -> vec4 {
	return vec4(sample_compare(t, s, uv, 0.5))
}'
old 'load or size' '@fragment
fn f(t: texture2d) -> vec4 {
	return load(t, ivec2(0, 0))
}'
old 'z and w of the position' '@fragment
fn f(@builtin(position) p: vec4) -> vec4 {
	return vec4(p.z)
}'
old 'z and w of the position' 'struct V {
	@builtin(position) p: vec4
	@location(0) c: vec4
}

fn far(v: V) -> vec4 {
	return v.p
}

@fragment
fn f(v: V) -> vec4 {
	return far(v)
}'
old 'they take 240 registers' '@fragment
fn f(@uniform(240) k: [vec4]) -> vec4 {
	return k[1]
}'
old '64-bit integers' '@fragment
fn f(@location(0) x: float) -> vec4 {
	return vec4(float(long(x)))
}' hlsl50

# @slot(n) and the list of resources
cat >"$dir/slot.fdg" <<'F'
struct Frame {
	tint: vec4
}

@fragment
fn fs(@location(0) uv: vec2, @slot(8) frame: Frame, @slot(3) color: texture2d, @slot(2) smp: sampler, @slot(4) spare: texture2d) -> vec4 {
	return frame.tint*sample(color, smp, uv)
}

@compute(8, 2)
fn go(@slot(8) frame: Frame, @slot(0) xs: [float], @slot(1) out: [float]) {
	out[0] = xs[0]*frame.tint.x
}
F
slots() {
    "$fledge" shader "$dir/slot.fdg" --target $1 --resources >"$dir/slots"
    shift
    for w; do grep -qF "$w" "$dir/slots" || fail "resources: no $w in $(cat "$dir/slots")"; done
}
slots msl '{"name":"frame","kind":"uniform","size":16,"number":8,"code":"frame"}' '{"name":"color","kind":"texture","number":3,"code":"color"}' '"workgroup":[8,2,1]' \
    '{"name":"xs","kind":"storage","access":"read","number":0,"code":"xs"}' '{"name":"out","kind":"storage","access":"read_write","number":1,"code":"out"}'
slots spirv '"name":"smp","kind":"sampler","number":2,"code":"fs_smp"'
slots hlsl50 '"number":8,"register":"b8","code":"fs_frame"' '"register":"t3"' '"register":"s2"' '"register":"u1"'
slots "hlsl30 --entry fs" '"number":0,"register":"c0"' '{"name":"color","kind":"texture","number":3,"register":"s3","sampler":"smp"}'
slots "webgl2 --entry fs" '{"name":"frame","kind":"uniform","size":16,"number":8,"code":"Frame_block_0Fragment"}' '"number":3,"code":"_group_0_binding_1_fs","sampler":"smp"'
grep -q spare "$dir/slots" && fail "resources: webgl2 has a texture that it does not use"
"$fledge" shader "$dir/slot.fdg" --target msl | grep -q 'frame \[\[buffer(8)\]\], texture2d<float> color \[\[texture(3)\]\], sampler smp \[\[sampler(2)\]\]' || fail "@slot in MSL"
"$fledge" shader "$dir/slot.fdg" --target gles310 --entry go | grep -q 'binding = 8' || fail "@slot in GLSL ES"
slot() {
    printf '@compute(1)\nfn f(%s) {\n\ta[0] = 1.0\n}\n' "$1" >"$dir/slot2.fdg"
    "$fledge" ${3:-check} "$dir/slot2.fdg" ${4:+--target $4} >"$dir/log" 2>&1
    grep -q "$2" "$dir/log" || fail "slot, $1: $(head -c 400 "$dir/log")"
}
slot '@slot(256) a: [float]' '"FDG0015".*@slot(n) stands before a buffer'
slot '@slot(1) a: [float], b: [float]' '"FDG0015".*both have the number 1'
slot '@slot(1) a: [float], @slot(1) t: texture2d' '"ok":true'
slot '@slot(1) a: [float], @slot(1) t: texture2d' 'counts buffers, textures and samplers together' shader wgsl
slot '@slot(1) a: [float], @slot(1) t: texture2d' 'texture(1)' shader msl

# A wrong name must not overwrite the last shader that the editor built.
for t in msl wgsl hlsl hlsl50 spirv glsl; do
    echo previous > "$dir/previous"
    if "$fledge" shader "$here/samename.fdg" --target "$t" --entry absent -o "$dir/previous" >"$dir/log" 2>&1 ||
        ! grep -q "no entry point" "$dir/log" || [ "$(cat "$dir/previous")" != previous ]; then
        fail "$t accepted a missing entry or overwrote the output"
    fi
    "$fledge" shader "$here/samename.fdg" --target "$t" --entry tint_run -o "$dir/only" >"$dir/log" 2>&1 ||
        { fail "$t --entry tint_run: $(head -c 400 "$dir/log")"; continue; }
    if [ "$t" = spirv ]; then
        if have spirv-dis; then
            spirv-dis "$dir/only" >"$dir/dis" && [ "$(grep -c OpEntryPoint "$dir/dis")" = 1 ] &&
                grep -q 'OpEntryPoint GLCompute .*"tint_run"' "$dir/dis" || fail "spirv did not select tint_run"
        fi
    elif [ "$t" != glsl ]; then
        grep -q ' tint_run(' "$dir/only" || fail "$t lost the selected name"
        grep -Eq ' (gloss_run|run)\(' "$dir/only" && fail "$t kept an unselected entry"
    fi
done
if "$fledge" shader "$here/samename.fdg" --target spirv --entry tint_run --entry-main -o "$dir/main.spv"; then
    if have spirv-val; then spirv-val "$dir/main.spv" || fail "invalid --entry-main output"; fi
    if have spirv-dis; then
        spirv-dis "$dir/main.spv" >"$dir/main.dis" && [ "$(grep -c OpEntryPoint "$dir/main.dis")" = 1 ] &&
            grep -Eq 'OpEntryPoint GLCompute .* "main"' "$dir/main.dis" || fail "missing SPIR-V main"
    fi
else
    fail "could not export tint_run as main"
fi
for args in "--target spirv" "--target hlsl --entry tint_run"; do
    "$fledge" shader "$here/samename.fdg" $args --entry-main -o "$dir/badmain" >"$dir/log" 2>&1 &&
        fail "invalid --entry-main accepted with $args"
done
# entry points of one name in two files: each is there, and --entry picks by the name in the target
for e in run tint_run; do
    out=$("$fledge" shader "$here/samename.fdg" --target glsl --entry "$e")
    [ "$(grep -c '^// fledge entry ' <<<"$out")" = 1 ] && grep -q "^// fledge entry $e compute" <<<"$out" || fail "samename --entry $e: $(head -c 400 <<<"$out")"
done
for t in msl; do
    out=$("$fledge" shader "$here/samename.fdg" --target $t)
    for w in go tint_go gloss_go same tint_same gloss_same run tint_run gloss_run; do grep -q "[ *]$w(" <<<"$out" || fail "samename $t: no $w"; done
done
# WGSL, and HLSL and SPIR-V from it, write a function called once into its caller (emit.rs, inlined): the entry points stay
for t in wgsl hlsl; do
    out=$("$fledge" shader "$here/samename.fdg" --target $t)
    for w in run tint_run; do grep -q "[ *]$w(" <<<"$out" || fail "samename $t: no $w"; done
done
# what a function of another file does is checked too: the GPU runs it
cat >"$dir/gpu2/far.fdg" <<'F'
fn deep(n: int) -> int {
    if n<1 {
        return 0
    }
    return deep(n-1)+1
}

fn slope(x: float) -> float {
    return dpdx(x)
}
F
for v in 'out: [int]|out[0] = far.deep(3)|no recursion' 'out: [float]|out[0] = far.slope(0.5)|works in a fragment shader only'; do
    IFS='|' read -r ps body want _ <<<"$v"
    printf 'use far\n\n@compute(8)\nfn k(@builtin(global_invocation_id) id: uvec3, %s) {\n\t%s\n}\n' "$ps" "$body" >"$dir/gpu2/near.fdg"
    out=$("$fledge" check "$dir/gpu2/near.fdg")
    case $out in *'"FDG0013"'*"$want"*) ;; *) fail "a function of another file: $out" ;; esac
done

# Tables of textures. An index that may differ within a draw or dispatch is marked as such for Vulkan and D3D12, also
# one made from the id of the workgroup; none is past the end; one from a uniform buffer needs no mark.
cat >"$dir/table.fdg" <<'F'
@compute(8)
fn mixed(@builtin(workgroup_id) wg: uvec3, textures: [texture2d; 7], out: [vec4]) {
    out[int(wg.x)] = load(textures[int(wg.x)], ivec2(0))
}
F
out=$("$fledge" shader "$dir/table.fdg" --target hlsl); grep -q 'NonUniformResourceIndex(min(uint(' <<<"$out" || fail "table, workgroup id, HLSL: $out"
out=$("$fledge" shader "$dir/table.fdg" --target msl); grep -q 'textures.t\[min(uint(.*), 6u)\]' <<<"$out" || fail "table, MSL: $out"
sed 's/@builtin(workgroup_id) wg: uvec3/p: ivec4/; s/wg\.x/p.x/g' "$dir/table.fdg" >"$dir/table1.fdg"
out=$("$fledge" shader "$dir/table1.fdg" --target hlsl); case $out in *NonUniformResourceIndex*) fail "table, uniform index: marked" ;; *'min(uint('*', 6u)'*) ;; *) fail "table, uniform index: $out" ;; esac
if have spirv-dis; then
    for v in table:1 table1:0; do
        "$fledge" shader "$dir/${v%:*}.fdg" --target spirv -o "$dir/table.spv" >/dev/null
        spirv-dis "$dir/table.spv" >"$dir/table.dis"
        got=$(grep -c 'OpDecorate .* NonUniform$' "$dir/table.dis")
        [ "$got" -gt 0 ] && got=1
        [ "$got" = "${v#*:}" ] || fail "${v%:*}, SPIR-V: NonUniform $got"
        # the module declares what it asks of the GPU
        caps="$(grep -c 'OpCapability SampledImageArrayDynamicIndexing' "$dir/table.dis") $(grep -c 'OpCapability SampledImageArrayNonUniformIndexing' "$dir/table.dis")"
        [ "$caps" = "1 ${v#*:}" ] || fail "${v%:*}, SPIR-V: capabilities $caps"
    done
fi
if have glslangValidator; then
    for v in tables:look:comp tablefrag:fs:frag; do
        IFS=: read -r n e st <<<"$v"
        # glslang does not know the mark
        sed 's/NonUniformResourceIndex//' "$dir/$n.hlsl" >"$dir/$n.g.hlsl"
        glslangValidator -D -V -S $st -e $e "$dir/$n.g.hlsl" -o "$dir/$n.x.spv" >"$dir/log" 2>&1 || fail "glslang $n: $(head -c 600 "$dir/log")"
    done
fi
for t in wgsl:WGSL glsl:'GLSL ES'; do
    case $("$fledge" shader "$dir/table.fdg" --target ${t%%:*}) in *'"FDG0023"'*"${t#*:}"*"no tables of textures"*) ;; *) fail "table: ${t%%:*} takes it" ;; esac
done
# on the CPU an index past the end stops the program, as everywhere; so does a table with too few textures
for v in '0|3|ok' '3|3|FDG1001' '0-1|3|FDG1001' '0|2|exactly 3 items'; do
    IFS='|' read -r i n want <<<"$v"
    cat >"$dir/table2.fdg" <<F
@compute(1)
fn k(@builtin(global_invocation_id) id: uvec3, textures: [texture2d; 3], which: [int], out: [vec4]) {
    out[0] = load(textures[which[0]], ivec2(0))
}

fn main() {
    let out = array(1, vec4(0.0))
    let textures: [texture2d] = []
    for i in 0..$n {
        push(textures, texture2d(1, 1, [1.0, 2.0, 3.0, 4.0]))
    }
    k(uvec3(0), textures, [$i+len(args())], out)
    print("ok")
}
F
    for mode in "" --interpret; do
        case $("$fledge" run $mode "$dir/table2.fdg" 2>&1) in *"$want"*) ;; *) fail "table on the CPU, index $i of $n $mode: $("$fledge" run $mode "$dir/table2.fdg" 2>&1)" ;; esac
    done
done

# ints wrap on a GPU: `unchecked { }` around all code changes nothing
mkdir "$dir/unchecked"
python3 "$here/unchecked.py" "$fledge" "$dir/unchecked" || bad=1

# Errors: code, a part of the message, then the program. A fix is applied with `fledge fix` and must check.
expect() {
    local code=$1 part=$2
    cat >"$dir/e.fdg"
    out=$("$fledge" check "$dir/e.fdg")
    case $out in
        *"\"$code\""*"$part"*) ;;
        *) fail "expected $code ($part): $out" ;;
    esac
}
fixes() {
    cat >"$dir/f.fdg"
    "$fledge" fix "$dir/f.fdg" >/dev/null
    out=$("$fledge" check "$dir/f.fdg")
    [ "$out" = '{"ok":true}' ] || fail "after fix: $out: $(cat "$dir/f.fdg")"
}
# addresses of buffers and draws that a compute shader encodes
expect FDG0013 "making a buffer_address" <<'F'
@compute(1)
fn k(xs: [u32], out: [u32]) {
    out[0] = load_u32(buffer_address(xs), 0)
}
F
expect FDG0006 "takes a buffer_address and the index" <<'F'
@compute(1)
fn k(at: [buffer_address], out: [u32]) {
    out[0] = load_u32(at[0], 0.5)
}
F
expect FDG0014 "a multiple of 8" <<'F'
struct Mesh {
    first: u32
    vertices: buffer_address
}

@compute(1)
fn k(m: Mesh, out: [u32]) {
    out[0] = load_u32(m.vertices, m.first)
}
F
expect FDG0015 "only a compute shader takes draw_commands" <<'F'
@fragment
fn f(commands: draw_commands) -> vec4 {
    return vec4(1.0)
}
F
expect FDG0006 "indices, a [u32]" <<'F'
@compute(1)
fn k(commands: draw_commands, indices: [float]) {
    draw_indexed(commands, 0, indices, 3, 1, 0, 0, 0)
}
F
expect FDG0013 "not a uniform or workgroup array" <<'F'
@compute(1)
fn k(commands: draw_commands, @uniform(4) colors: [vec4]) {
    set_fragment_buffer(commands, 0, colors, 0, 0)
}
F
expect FDG0013 'struct `Cell` holds itself' <<'F'
struct Cell {
	n: int
	next: Cell
}
@compute(1)
fn step(@builtin(global_invocation_id) id: uvec3, cells: [Cell]) {
	cells[int(id.x)].n = 1
}
F
expect FDG0013 'struct `Cell` holds itself' <<'F'
struct Cell {
	n: int
	b: Box
}
struct Box {
	c: Cell
}
@compute(1)
fn step(@builtin(global_invocation_id) id: uvec3, @workgroup(4) cells: [Cell], o: [int]) {
	o[0] = cells[0].n
}
F
expect FDG0005 'unknown type `t`' <<'F'
fn search(c: t) { var f = 0 }
@compute() fn s(@b() c: [c], s: [c]) { e = search((t),) }
F
expect FDG0013 "a str cannot run on the GPU" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    let s = "x"
    out[0] = 1.0
}
F
expect FDG0013 "no recursion" <<'F'
fn f(n: int) -> int {
    if n < 1 {
        return 0
    }
    return f(n - 1)
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    out[0] = float(f(3))
}
F
# generic functions, and variables outside of the functions; a built-in function that has the name of a generic one is itself
expect FDG0013 '`keep`, which is not a function of this file' <<'F'
fn keep[T: ord](x: T, lo: T, hi: T) -> T = x<lo ? lo : (x>hi ? hi : x)
@compute(64)
fn cs(@builtin(global_invocation_id) id: uvec3, out: [float]) { out[int(id.x)] = keep(float(id.x), 0.0, 1.0) }
fn main() { print(keep(5, 1, 3)) }
F
expect FDG0013 'the GPU does not see `up`' <<'F'
let up = vec3(1.0)
@compute(64)
fn cs(@builtin(global_invocation_id) id: uvec3, out: [float]) { out[int(id.x)] = up.y }
fn main() { print(up.x) }
F
cat > "$dir/named.fdg" <<'F'
struct Item { x: int, dir: vec3 }
fn clamp[T: ord](x: T, lo: T, hi: T) -> T = x<lo ? lo : (x>hi ? hi : x)
@compute(64)
fn cs(@builtin(global_invocation_id) id: uvec3, out: [float]) { out[int(id.x)] = clamp(float(id.x), 0.0, 1.0) }
fn work(es: [Item]) { parallel for e in es { e.dir = vec3(1.0, 1.0, 2.0) } }
fn main() {
	let es = [Item { x: 1, dir: vec3(0.0) }]
	work(es)
	print(clamp(5, 1, 3), es[0].dir.z)
}
F
out=$("$fledge" run "$dir/named.fdg" 2>&1); [ "$out" = "3 2.0" ] || fail "a generic clamp beside a shader: $out"
out=$("$fledge" shader "$dir/named.fdg" --target wgsl 2>&1); case $out in *"clamp(f32(id.x), 0.0, 1.0)"*) ;; *) fail "the clamp of a shader beside a generic one: $out" ;; esac
# min, max, abs, sqrt, floor and int too, in every target
for target in wgsl spirv msl hlsl glsl; do
	out=$("$fledge" shader tests/ok/generic_beside_shader.fdg --target $target -o "$dir/beside.$target" 2>&1); case $out in *'"ok":true'*) ;; *) fail "a generic min beside a shader, $target: $out" ;; esac
done
grep -q "min(work_us\[i\], 50u)" "$dir/beside.wgsl" || fail "the min of a shader beside a generic one: $(cat "$dir/beside.wgsl")"
expect FDG0006 '`min` takes 1 or 2 argument(s), got 0' <<'F'
fn min[T: num](a: T, b: T) -> T = a<b ? a : b
@compute(1)
fn cs(@builtin(global_invocation_id) id: uvec3, out: [int]) { out[int(id.x)] = min() }
F
expect FDG0003 'there are no methods' <<'F'
fn abs[T: num](a: T) -> T = a*a
@compute(1)
fn cs(@builtin(global_invocation_id) id: uvec3, xs: [int], out: [int]) { out[0] = xs[0].abs() }
F
cat > "$dir/wide.fdg" <<'F'
fn abs[T: num](a: T) -> T = a*a
@compute(1)
fn cs(@builtin(global_invocation_id) id: uvec3, xs: [u64], out: [u64]) { out[id.x] = abs(xs[id.x]) }
fn main() {
	let out: [u64] = [0]
	cs(uvec3(0), [18446744073709551613], out)
	print(out[0], abs(3))
}
F
out=$("$fledge" run "$dir/wide.fdg" 2>&1); [ "$out" = "18446744073709551613 9" ] || fail "abs of an u64 in a shader: $out"
# a function of an impl runs in a shader, `abs` too
cat > "$dir/impl.fdg" <<'F'
struct P { x: f32 }
interface Big { fn abs(a: Self) -> f32 }
impl Big for P { fn abs(a: P) -> f32 = a.x*2.0 }
@compute(1)
fn cs(@builtin(global_invocation_id) id: uvec3, ps: [P], out: [f32]) { out[0] = abs(ps[0]) }
fn main() {
	let out = [f32(0.0)]
	cs(uvec3(0), [P { x: 3.5 }], out)
	print(out[0])
}
F
out=$("$fledge" run "$dir/impl.fdg" 2>&1); [ "$out" = 7.0 ] || fail "the abs of an impl in a shader: $out"
out=$("$fledge" shader "$dir/impl.fdg" --target wgsl 2>&1); case $out in *" * 2.0"*) ;; *) fail "the abs of an impl in a shader: $out" ;; esac
# an impl of an interface of another file: its functions are lib.length there, and `length` is the built-in one
mkdir -p "$dir/far"
cat > "$dir/far/lib.fdg" <<'F'
interface Sized { fn length(x: Self) -> f32 }
fn size[T: Sized](x: T) -> f32 = length(x)
F
cat > "$dir/far/main.fdg" <<'F'
use lib
struct Bar { at: vec2 }
impl lib.Sized for Bar { fn length(x: Bar) -> f32 = length(x.at)*2.0 }
fn main() { print(length(vec2(3.0, 4.0)), lib.length(Bar { at: vec2(3.0, 4.0) }), lib.size(Bar { at: vec2(0.0, 2.0) })) }
F
out=$("$fledge" run "$dir/far/main.fdg" 2>&1); [ "$out" = "5.0 10.0 4.0" ] || fail "length beside an impl of another file's interface: $out"
# the same with code that makes the program again: the result must not depend on that
cat > "$dir/again.fdg" <<'F'
use json
struct A { n: int }
fn f(o: uvec2?) { if let q = o { print(q.x*2) } }
fn main() {
	f(uvec2(4000000000))
	print(json.write(A { n: 1 }))
}
F
out=$("$fledge" run "$dir/again.fdg" 2>&1 | tr '\n' ' '); [ "$out" = '3705032704 {"n":1} ' ] || fail "a lane beside json.write: $out"
expect FDG0013 '`print` cannot run' <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3) {
    print(1)
}
F
# Buffer helpers use the existing bindings. The same array may be both read and written.
cat >"$dir/buf.fdg" <<'F'
fn sum(xs: [float]) -> float {
    return xs[0]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    out[0] = sum(out)
}
@compute(64)
fn other(xs: [float], ys: [float]) {
    ys[0] = sum(xs)
}
F
"$fledge" shader "$dir/buf.fdg" --target wgsl -o "$dir/buf.wgsl" >/dev/null || fail "two entries with the same helper"
grep -Fq 'var<storage, read_write> k_out:' "$dir/buf.wgsl" || fail "buffer read and written"
grep -Fq 'var<storage, read> other_xs:' "$dir/buf.wgsl" || fail "same helper reads a different buffer"
grep -Fq '@binding(0) var<storage, read> blend_first:' "$dir/buffer_helpers.wgsl" || fail "buffer helper read access"
grep -Fq '@binding(2) var<storage, read_write> blend_dst:' "$dir/buffer_helpers.wgsl" || fail "nested helper write access"
grep -Fq '@binding(4) var<storage, read_write> blend_counts: array<atomic<i32>>' "$dir/buffer_helpers.wgsl" || fail "atomic write through a helper"
grep -Fq 'const device int* first [[buffer(0)]]' "$dir/buffer_helpers.metal" || fail "Metal helper read access"
grep -Fq 'device atomic_int* counts [[buffer(4)]]' "$dir/buffer_helpers.metal" || fail "Metal helper atomic binding"
expect FDG0007 'writes to the @uniform(n) array' <<'F'
fn update(xs: [vec4]) {
    xs[0] = vec4(0.0)
}
fn forward(items: [vec4]) {
    update(items)
}
@compute(1)
fn k(@uniform(1) data: [vec4]) {
    forward(data)
}
F
expect FDG0013 'a GPU helper takes a buffer by its parameter name' <<'F'
fn first(xs: [int]) -> int {
    return xs[0]
}
@compute(1)
fn k(out: [int]) {
    let a = array(3, 0)
    out[0] = first(a)
}
F
expect FDG0013 'hides a parameter' <<'F'
fn pick(xs: [int]) -> int {
    return xs[0]
}
@compute(1)
fn k(out: [int]) {
    if out[0]>0 {
        let out = array(3, 0)
        let a = pick(out)
    }
}
F
expect FDG0013 'an array, except a parameter' <<'F'
fn leak(xs: [float]) -> [float] {
    return xs
}
@compute(1)
fn k(out: [float]) {
    out[0] = leak(out)[0]
}
F
# a long is an i64 on the GPU, which WGSL does not have
cat >"$dir/l.fdg" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    let x: long = 5
    out[0] = float(x)
}
F
out=$("$fledge" shader "$dir/l.fdg" --target wgsl 2>&1) && fail "wgsl of a long: $out"
case $out in *"64-bit integers"*) ;; *) fail "wgsl of a long: $out" ;; esac
"$fledge" shader "$dir/l.fdg" --target msl >/dev/null || fail "msl of a long"
case $out in *'"FDG0023"'*) ;; *) fail "wgsl of a long: not FDG0023: $out" ;; esac
# a constant that is infinite, no number or divides by zero has no value in WGSL: an error that shows it, not an internal one
for x in '1.0/0.0' 'sqrt(-1.0)' '1e38*10.0' 'float(int(id.x)/NONE)'; do
    printf 'const NONE = 0\n\n@compute(64)\nfn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {\n\tout[0] = %s\n}\n' "$x" >"$dir/l.fdg"
    out=$("$fledge" shader "$dir/l.fdg" --target wgsl 2>&1) && fail "wgsl of $x: $out"
    case $out in *'"FDG0023","message":"`k`: a constant in `k_out[0] = '*) ;; *) fail "wgsl of $x: $out" ;; esac
    "$fledge" shader "$dir/l.fdg" --target msl >/dev/null || fail "msl of $x"
done
# names of the program that are like made-up ones: in Metal, which only macOS compiles
"$fledge" shader "$here/made_names.fdg" --target msl >"$dir/made.metal"
for x in 'struct vs_in_own {' 'float(i), 1.0f), vs_in(q)' 'uint i_in_own \[\[vertex_id\]\]' 'float4(vs3_in.x, vs3_in.y' 'i < i_end2;'; do
    grep -q "$x" "$dir/made.metal" || fail "msl of made_names.fdg: no $x"
done
# ray queries and mesh shaders: not in WGSL nor GLSL ES (FDG0023, naming the target)
for t in wgsl:WGSL glsl:"GLSL ES"; do
    out=$("$fledge" shader "$here/rayquery.fdg" --target "${t%%:*}" 2>&1)
    case $out in *'"FDG0023"'*"${t#*:}"*"no ray queries"*) ;; *) fail "${t%%:*} of a ray query: $out" ;; esac
    out=$("$fledge" shader "$here/mesh.fdg" --target "${t%%:*}" 2>&1)
    case $out in *'"FDG0023"'*"${t#*:}"*"no mesh shaders"*) ;; *) fail "${t%%:*} of a mesh shader: $out" ;; esac
done
out=$("$fledge" shader "$here/half.fdg" --target glsl --entry shade 2>&1)
case $out in *'"FDG0023"'*"f16"*) ;; *) fail "glsl of an f16 buffer: $out" ;; esac
# one image that is loaded and stored: GLSL ES and shader model 5 have it for 3 formats
printf '@compute(1)\nfn cs(@builtin(global_invocation_id) id: uvec3, @format(rgba16float) c: image2d) {\n\tstore(c, ivec2(id.xy), load(c, ivec2(id.xy))*2.0)\n}\n\nfn main() {}\n' >"$dir/both.fdg"
for t in glsl hlsl50; do
    out=$("$fledge" shader "$dir/both.fdg" --target $t)
    case $out in *'"FDG0023"'*"rgba16float"*) ;; *) fail "$t loads and stores an rgba16float: $out" ;; esac
done
# always out of range: the same error as from check, no internal one
wrong() {
    printf 'const BIG = 2\n\n@compute(%s)\nfn cs(xs: [int], vs: [vec3], ms: [mat3]) {\n\t%s\n}\n\nfn main() {}\n' "$1" "$2" >"$dir/wrong.fdg"
    out=$("$fledge" shader "$dir/wrong.fdg" --target spirv -o "$dir/wrong.spv")
    case $out in *"\"$3\""*"$4"*) ;; *) fail "$2: $out" ;; esac
    out=$("$fledge" check "$dir/wrong.fdg")
    case $out in *"\"$3\""*"$4"*) ;; *) fail "check: $2: $out" ;; esac
}
wrong 1 'xs[0] = xs[-1]' FDG0030 "the index is -1 here"
wrong 1 'vs[0].x = vs[0][3]' FDG0030 "the vector has 3 lanes, 0 to 2"
wrong 1 'vs[0][-1] = 1.0' FDG0030 "the vector has 3 lanes, 0 to 2"
wrong 1 'ms[0][4] = vs[0]' FDG0030 "the matrix has 3 columns, 0 to 2"
wrong 1 'xs[0] = subgroup_broadcast(xs[1], -1)' FDG0030 "lanes start at 0"
wrong 100000 'xs[0] = 1' FDG0015 "a workgroup of 100000"
# where check does not look
printf '@compute(1)\nfn cs(xs: [int]) {\n\tif atomic_exchange(xs[-1], 1)==0 {\n\t\txs[0] = 1\n\t}\n}\n\nfn main() {}\n' >"$dir/wrong.fdg"
out=$("$fledge" shader "$dir/wrong.fdg" --target hlsl)
case $out in *'"FDG0030"'*"always out of range"*) ;; *) fail "atomic_exchange(xs[-1], 1): $out" ;; esac
# a conversion whose value nobody takes: `int(x);` declares an x in C++
printf '@compute(1)\nfn cs(xs: [float], n: int) {\n\tfloat(n)\n\txs[0] = float(n)\n}\n\nfn main() {}\n' >"$dir/cast.fdg"
out=$("$fledge" shader "$dir/cast.fdg" --target msl)
[[ $out == *"(void)float(n);"* ]] || fail "a conversion as a statement: $out"
# a mistake in a struct of a shader: an error, no panic
printf 'struct Found {\n\tif x>1 {\n\tat: ivec3\n}\n\nfn f(a: Found) -> Found {\n\treturn a\n}\n\n@compute(1)\nfn cs(out: [int]) {\n\tlet a = f(Found { at: ivec3(1) })\n\tout[0] = a.at.x\n}\n' >"$dir/half.fdg"
out=$("$fledge" check "$dir/half.fdg" 2>&1)
case $out in *panicked*) fail "check of half a struct: $out" ;; *'"FDG0002"'*) ;; *) fail "check of half a struct: $out" ;; esac
# a struct that does not exist
printf 'fn search(k: int) -> Found {\n\tvar f = Found { at: k }\n\treturn f\n}\n\n@compute(1)\nfn cs(out: [int]) {\n\tlet f = search(1)\n\tout[0] = 1\n}\n\nfn main() {}\n' >"$dir/none.fdg"
out=$("$fledge" check "$dir/none.fdg" 2>&1)
case $out in *panicked* | *'"at":"1:1"'*) fail "check of an unknown struct: $out" ;; *'"FDG0005"'*'`Found`'*) ;; *) fail "check of an unknown struct: $out" ;; esac
expect FDG0006 "f16" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [f16], xs: [float]) {
    out[0] = out[1]+xs[0]
}
F
expect FDG0013 "mesh" <<'F'
struct V {
    @builtin(position) pos: vec4
}
@mesh(1)
fn m(rs: [vec4], @vertices(3) vs: [V], @triangles(1) ts: [uvec3]) {
    mesh_counts(3, 1)
    vs[0] = V { pos: rs[0] }
    vs[1] = vs[0]
}
F
expect FDG0013 "ray_query" <<'F'
fn f(q: ray_query) -> bool {
    return ray_proceed(q)
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, s: acceleration_structure, out: [float]) {
    var q = ray_query(s, vec3(0.0), vec3(0.0, 0.0, 1.0), 0.0, 1.0, 0, 255)
    out[0] = select(0.0, 1.0, f(q))
}
F
expect FDG0013 "fragment shader only" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    discard()
}
F
expect FDG0013 "dpdx works in a fragment shader only" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    out[0] = dpdx(out[1])
}
F
expect FDG0006 "takes an item of an array of int or u32" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [int]) {
    var x = 0
    out[0] = atomic_add(x, 1)
}
F
expect FDG0015 "stands before an image2d parameter" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @format(rgb9e5) img: image2d) {
    store(img, ivec2(0, 0), vec4(1.0))
}
F
expect FDG0006 "not (depth2d, sampler, vec2, float)" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, d: depth2d, s: sampler, out: [float]) {
    out[0] = sample_compare(d, s, vec2(0.5), 0.5)
}
F
fixes <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, t: texture2d_array, s: sampler, out: [vec4]) {
    out[0] = sample_level(t, s, vec2(0.5), 0, 1)
}
F
expect FDG0006 "does not work on vec3 and vec2" <<'F'
fn main() {
    let v = vec3(1.0) + vec2(1.0)
}
F
# an inline function whose parameters have no types (tests/ok/vector_types.fdg has one with a written type)
expect FDG0006 "parameter of an inline function" <<'F'
fn main() {
    let f = v => v + vec2(2.0)
}
F
expect FDG0006 "vec3 needs 3 numbers" <<'F'
fn main() {
    let v = vec3(1.0, 2.0)
}
F
expect FDG0005 'has no `xq`' <<'F'
fn main() {
    let v = vec3(1.0)
    let w = v.xq
}
F
expect FDG0006 "compare their lanes" <<'F'
fn main() {
    let ok = vec2(1.0) == vec2(1.0)
}
F
expect FDG0007 "read-only, also its parts" <<'F'
struct P {
    a: float
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    p.a = 2.0
}
F
expect FDG0013 'the GPU does not see `T`' <<'F'
let T = [1.0, 2.0]
@compute(1)
fn f(@builtin(global_invocation_id) id: uvec3, out: [float]) {
	out[0] = T[int(id.x)]
}
F
expect FDG0013 'the GPU does not see `T`' <<'F'
const T: [long] = [1, 5000000000]
@compute(1)
fn f(@builtin(global_invocation_id) id: uvec3, out: [float]) {
	out[0] = float(T[int(id.x)])
}
F
expect FDG0030 'the index is 2 here, and `T` has 2 items' <<'F'
const T = [1.0, 2.0]
@compute(1)
fn f(@builtin(global_invocation_id) id: uvec3, out: [float]) {
	out[0] = T[len(T)]
}
F
expect FDG0007 'the constant table `T` can only be read' <<'F'
const T = [1.0, 2.0]
@compute(1)
fn f(@builtin(global_invocation_id) id: uvec3, out: [float]) {
	T[0] = 3.0
	out[0] = T[int(id.x)]
}
F
expect FDG0015 "@workgroup stands before one name" <<'F'
@compute(64)
fn f(@workgroup(64) a, b: [float], out: [float]) {
	out[0] = a[0]+b[0]
}
F
expect FDG0015 "@workgroup(n) stands before an array parameter of a compute shader" <<'F'
@fragment
fn f(@location(0) uv: vec2, @workgroup(8) t: [float]) -> vec4 {
	return vec4(t[0])
}
F
expect FDG0015 "@workgroup(n) stands before an array parameter of a compute shader" <<'F'
@compute(8)
fn f(@workgroup(8) t: float) {
}
F
expect FDG0013 "an image2d is a parameter of an entry point only" <<'F'
fn put(img: image2d, p: ivec2) {
	store(img, p, vec4(1.0))
}

@compute(8)
fn f(@builtin(global_invocation_id) id: uvec3, img: image2d) {
	put(img, ivec2(int(id.x), 0))
}
F
expect FDG0006 "the offset is ivec2(dx, dy) of integer literals from -8 to 7" <<'F'
@fragment
fn f(@location(0) uv: vec2, t: texture2d, s: sampler) -> vec4 {
	let k = 1
	return sample(t, s, uv, ivec2(k, 0))
}
F
expect FDG0006 "the offset is ivec2(dx, dy) of integer literals from -8 to 7" <<'F'
@fragment
fn f(@location(0) uv: vec2, t: texture2d, s: sampler) -> vec4 {
	return sample(t, s, uv, ivec2(8, 0))
}
F
expect FDG0015 "workgroup size" <<'F'
@compute
fn k(@builtin(global_invocation_id) id: uvec3) {
}
F
expect FDG0015 "no attribute @group" <<'F'
@compute(64)
fn k(@group(0) id: uvec3) {
}
F
expect FDG0015 "a vertex shader returns" <<'F'
@vertex
fn v(@builtin(vertex_index) i: int) -> float {
    return 1.0
}
F
expect FDG0014 "is a multiple of 16 bytes, but a float is 4" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(8) xs: [float], out: [float]) {
    out[0] = xs[0]
}
F
expect FDG0014 "holds at most 65536" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(5000) xs: [vec4], out: [float]) {
    out[0] = xs[0].x
}
F
expect FDG0007 "which a shader only reads" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(8) xs: [vec4], out: [float]) {
    xs[0] = vec4(1.0)
}
F
expect FDG0015 "before an array parameter of an entry point" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(8) x: vec4, out: [float]) {
    out[0] = x.x
}
F
expect FDG0014 "its size is a multiple of 16" <<'F'
struct L {
    v: vec2
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(8) ls: [L], out: [float]) {
    out[0] = ls[0].v.x
}
F
expect FDG0013 "only some pixels get here" <<'F'
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler) -> vec4 {
    if p.x<8.0 {
        return sample(t, s, p.xy/16.0)
    }
    return vec4(0.0)
}
F
expect FDG0013 "only some pixels get here" <<'F'
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler) -> vec4 {
    if p.x<8.0 {
        return vec4(0.0)
    }
    return sample(t, s, p.xy/16.0)
}
F
expect FDG0013 '`look` uses `sample`, which' <<'F'
fn look(t: texture2d, s: sampler, uv: vec2) -> vec4 {
    return sample(t, s, uv)
}
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler) -> vec4 {
    var c = vec4(0.0)
    for i in 0..int(p.x) {
        c += look(t, s, p.xy/16.0)
    }
    return c
}
F
expect FDG0013 "compares neighbouring pixels" <<'F'
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler) -> vec4 {
    var d = 0.0
    if sample_level(t, s, p.xy, 0.0).x>0.5&&dpdx(p.x*p.x)>0.5 {
        d = 1.0
    }
    return vec4(d)
}
F
expect FDG0013 "runs in a fragment shader" <<'F'
fn look(t: texture2d, s: sampler, uv: vec2) -> vec4 {
    return sample(t, s, uv)
}
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler) -> vec4 {
    return look(t, s, p.xy)
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, t: texture2d, s: sampler, out: [float]) {
    out[0] = look(t, s, vec2(0.5)).x
}
F
# the same for all pixels: a uniform condition, a loop of a fixed length, after a loop, in a helper
cat >"$dir/same.fdg" <<'F'
struct P {
    on: int
    n: int
}
fn look(t: texture2d, s: sampler, uv: vec2, k: int) -> vec4 {
    if k>2 {
        return vec4(0.0)
    }
    return sample(t, s, uv)
}
@fragment
fn fs(@builtin(position) p: vec4, t: texture2d, s: sampler, u: P) -> vec4 {
    var c = vec4(0.0)
    var m = 0
    while m<u.n {
        if u.on==m {
            c += sample(t, s, p.xy/16.0)
        }
        c += look(t, s, p.xy, m)
        m += 1
    }
    for i in 0..4 {
        if p.x<float(i) {
            c += sample_level(t, s, p.xy, 0.0)
            break
        }
    }
    if p.y<4.0 {
        c.x = 1.0
    }
    return c+sample_bias(t, s, p.xy/16.0, 1.0)*dpdx(c.x)
}
F
out=$("$fledge" check "$dir/same.fdg") || fail "uniformity: $out"
for t in msl wgsl spirv hlsl webgl2; do
    "$fledge" shader "$dir/same.fdg" --target $t -o "$dir/same.out" >"$dir/log" 2>&1 || fail "uniformity $t: $(head -c 400 "$dir/log")"
done
# in a compute or a vertex shader `sample` reads level 0, and may stand anywhere
cat >"$dir/zero.fdg" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, t: texture2d, s: sampler, out: [float]) {
    if id.x%2==0 {
        out[id.x] = sample(t, s, vec2(float(id.x), 0.5)).x
    }
}
@vertex
fn vs(@location(0) p: vec2, t: texture2d, s: sampler) -> vec4 {
    return sample(t, s, p)
}
F
"$fledge" shader "$dir/zero.fdg" --target msl -o "$dir/zero.metal" >"$dir/log" || fail "sample in compute: $(cat "$dir/log")"
[ "$(grep -c 'level(0.0f)' "$dir/zero.metal")" = 2 ] || fail "sample in compute and vertex shaders is not level 0 in MSL"
"$fledge" shader "$dir/zero.fdg" --target wgsl -o "$dir/zero.wgsl" >"$dir/log" || fail "sample in compute: $(cat "$dir/log")"
[ "$(grep -c 'textureSampleLevel(.*0.0)' "$dir/zero.wgsl")" = 2 ] || fail "sample in compute and vertex shaders is not level 0 in WGSL"
# discard() in a shader that returns a struct: the CPU returns zeros of every field
cat >"$dir/drop.fdg" <<'F'
struct Out {
    @location(0) color: vec4
    @location(1) id: uvec4
    @builtin(frag_depth) depth: float
}
@fragment
fn fs(@location(0) q: vec2) -> Out {
    if dot(q, q)>1.0 {
        discard()
    }
    return Out { color: vec4(q, 0.0, 1.0), id: uvec4(1), depth: q.x }
}
fn main() {
    print(fs(vec2(2.0, 0.0)).id.x)
    print(fs(vec2(0.5, 0.0)).id.x)
}
F
[ "$("$fledge" run "$dir/drop.fdg" 2>&1 | tr '\n' ' ')" = "0 1 " ] || fail "discard in a struct: $("$fledge" run "$dir/drop.fdg" 2>&1 | head -c 400)"
for t in msl wgsl spirv hlsl; do
    "$fledge" shader "$dir/drop.fdg" --target $t -o "$dir/drop.out" >"$dir/log" 2>&1 || fail "discard $t: $(head -c 400 "$dir/log")"
done
expect FDG0014 'write [vec4; N/4]' <<'F'
struct P {
    xs: [float; 8]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0]
}
F
expect FDG0014 'write [vec4; N]' <<'F'
struct P {
    xs: [vec3; 8]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].x
}
F
expect FDG0014 'the length of [T; N] is from 1' <<'F'
struct P {
    xs: [vec4; 0]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].x
}
F
expect FDG0014 'a constant of this file' <<'F'
const K = 2.5
struct P {
    xs: [vec4; K]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].x
}
F
expect FDG0014 'holds at most 65536' <<'F'
struct P {
    xs: [vec4; 4097]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].x
}
F
expect FDG0014 'an array of arrays' <<'F'
struct Q {
    ys: [vec4; 2]
}
struct P {
    xs: [Q; 2]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].ys[0].x
}
F
expect FDG0014 'no entry point takes this one' <<'F'
struct Q {
    ys: [vec4; 2]
}
struct P {
    xs: [vec4; 2]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.xs[0].x
}
F
expect FDG0002 'is the type of a field of a shader struct only' <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, xs: [float; 4], out: [float]) {
    out[0] = xs[0]
}
F
expect FDG0014 'a parameter of an entry point only' <<'F'
fn f(ts: [texture2d; 4]) -> vec4 {
    return load(ts[0], ivec2(0))
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, ts: [texture2d; 4], out: [vec4]) {
    out[0] = load(ts[1], ivec2(0))
}
F
expect FDG0013 'keep the index, not the texture' <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, ts: [texture2d; 4], out: [vec4]) {
    let t = ts[int(id.x)]
    out[0] = load(t, ivec2(0))
}
F
expect FDG0013 'keep the index, not the texture' <<'F'
fn f(t: texture2d) -> vec4 {
    return load(t, ivec2(0))
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, ts: [texture2d; 4], out: [vec4]) {
    out[0] = f(ts[int(id.x)])
}
F
expect FDG0014 'at most 4096' <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, ts: [texture2d; 5000], out: [vec4]) {
    out[0] = load(ts[0], ivec2(0))
}
F
expect FDG0013 'stays in its buffer' <<'F'
struct P {
    xs: [vec4; 2]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    let a = p.xs
    out[0] = a[0].x
}
F
expect FDG0013 'a struct with an array of fixed length' <<'F'
struct P {
    xs: [vec4; 2]
}
fn f(p: P) -> float {
    return p.xs[0].x
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = f(p)
}
F
expect FDG0007 'read-only' <<'F'
struct P {
    xs: [vec4; 2]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    p.xs[0] = vec4(1.0)
    out[0] = 1.0
}
F
# the offsets of the fields of tests/shaders/fixed.fdg in SPIR-V: those that its .gpu file writes for Metal and D3D12
if have spirv-dis; then
    "$fledge" shader "$here/fixed.fdg" --target spirv -o "$dir/fixed.spv" >/dev/null
    got=$(spirv-dis "$dir/fixed.spv" | awk '/OpMemberDecorate .* Offset/ { s[$2] = s[$2] " " $NF } END { for (i in s) print s[i] }' | sort)
    for want in " 0 96 352 448 452 456 460 464 560 572 576 624 656 664 668" " 0 12 16" " 0 12 16 28" " 0 16"; do
        grep -qx "$want" <<<"$got" || fail "offsets of [T; N]: no$want in $got"
    done
fi
# [T; N] on the CPU: exactly N items, in a uniform and in the first item of a storage buffer; fmt and outline keep it
cat >"$dir/fixed.fdg" <<'F'
const N = 4
struct P {
	xs: [vec4; N]
}

struct Cell {
	ids: [int; 2]
}

@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, cells: [Cell], out: [float]) {
	out[0] = p.xs[0].x+float(cells[0].ids[1])
}

fn main() {
	let out: [float] = array(1, 0.0)
	let good = P { xs: array(N, vec4(1.0)) }
	k(uvec3(0, 0, 0), good, [Cell { ids: [1, 2] }], out)
	print(out[0])
	k(uvec3(0, 0, 0), A, [Cell { ids: B }], out)
}
F
"$fledge" fmt --check "$dir/fixed.fdg" >/dev/null || fail "fmt changes [T; N]"
# a length that the compiler cannot know stops the program; one that it knows is an error already (FDG0024)
for v in 'P { xs: array(3+len(args()), vec4(1.0)) }|[1, 2]|len(p.xs) = 3' 'P { xs: array(5+len(args()), vec4(1.0)) }|[1, 2]|len(p.xs) = 5' 'good|[1, 2, 3]|len(cells[0].ids) = 3'; do
    IFS='|' read -r a b want <<<"$v"
    sed "s/A, \[Cell/$a, [Cell/; s/ids: B/ids: $b/" "$dir/fixed.fdg" >"$dir/len.fdg"
    for mode in "" --interpret; do
        out=$("$fledge" run $mode "$dir/len.fdg" 2>&1) && fail "[T; N] took $v $mode"
        case $out in 3.0*"$want"*) ;; *) fail "[T; N] length $mode: $out" ;; esac
    done
done
sed "s/A, \[Cell/P { xs: array(3, vec4(1.0)) }, [Cell/; s/ids: B/ids: [1, 2]/" "$dir/fixed.fdg" >"$dir/len.fdg"
out=$("$fledge" check "$dir/len.fdg") && fail "[T; N] took a known wrong length"
case $out in *FDG0024*"exactly 4 items"*) ;; *) fail "[T; N] known length: $out" ;; esac
# the array of a @uniform(n) has exactly n items on the CPU too, shorter or longer
for k in 2 5; do
    cat >"$dir/len.fdg" <<F
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, @uniform(4) xs: [vec4], out: [float]) {
    out[0] = xs[0].x
}

fn main() {
    k(uvec3(0, 0, 0), array($k+len(args()), vec4(1.0)), array(1, 0.0))
}
F
    for mode in "" --interpret; do
        out=$("$fledge" run $mode "$dir/len.fdg" 2>&1) && fail "@uniform(4) took $k items $mode"
        case $out in *"exactly 4 items"*"len(xs) = $k"*) ;; *) fail "@uniform length $mode: $out" ;; esac
    done
done
expect FDG0014 "starts at a multiple of 16" <<'F'
struct P {
    a: float
    v: vec3
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = p.a
}
F
expect FDG0014 "a bool cannot be in a GPU buffer" <<'F'
struct P {
    on: bool
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, p: P, out: [float]) {
    out[0] = 1.0
}
F
fixes <<'F'
struct P {
    a: float
    v: vec3
    b: float
}
@compute
fn k(@builtin(global_id) id: uvec3, p: P, out: [vec4]) {
    out[int(id.x)] = vec4(p.v * 2, p.a + p.b)
}
F
# vector code also runs on the CPU alone, with value semantics
cat >"$dir/v.fdg" <<'F'
fn main() {
    var a = vec3(1.0, 2.0, 3.0)
    let b = a
    a.x = 10.0
    a.yz += vec2(1.0)
    let m = mat2(vec2(1.0, 2.0), vec2(3.0, 4.0))
    let v = m * vec2(1.0, 1.0)
    print(b.x)
    print(a.x + a.y + a.z)
    print(v.x + v.y * 10.0)
    print(dot(a.zyx, vec3(1.0)))
}
F
out=$("$fledge" run "$dir/v.fdg" | tr '\n' ' ')
[ "$out" = "1.0 17.0 64.0 17.0 " ] || fail "vectors on the CPU: $out"
exit $bad
