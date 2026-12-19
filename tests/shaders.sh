#!/bin/bash
# Shaders (spec/shaders.md). Every sample in tests/shaders checks, runs the same on the CPU in all modes, and
# gives valid code for every target: MSL (xcrun metal), WGSL (naga), SPIR-V (spirv-val), HLSL (glslang's HLSL
# front end); a validator that is not installed is skipped. On macOS each sample with a NAME.gpu file runs on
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
if [ $metal = 1 ]; then
    clang -fobjc-arc -O2 "$here/host/metalrun.m" -framework Metal -framework Foundation -o "$dir/metalrun" || fail "metalrun does not build"
fi

for f in "$here"/*.fdg; do
    n=$(basename "$f" .fdg)
    out=$("$fledge" check "$f") || fail "check $n: $out"
    out=$("$fledge" test "$f") || fail "test $n: $out"
    "$fledge" run "$f" >"$dir/$n.run" 2>&1 || fail "run $n: $(head -c 400 "$dir/$n.run")"
    "$fledge" run --interpret "$f" >"$dir/$n.int" 2>&1 || fail "run --interpret $n: $(head -c 400 "$dir/$n.int")"
    cmp -s "$dir/$n.run" "$dir/$n.int" || fail "run --interpret $n: output differs from run: $(diff "$dir/$n.run" "$dir/$n.int" | head -4)"
    if "$fledge" build "$f" -o "$dir/$n.bin" >"$dir/log" 2>&1; then
        "$dir/$n.bin" >"$dir/$n.out" 2>&1 && cmp -s "$dir/$n.run" "$dir/$n.out" || fail "build $n: output differs from run: $(diff "$dir/$n.run" "$dir/$n.out" | head -4)"
    else
        fail "build $n: $(head -c 400 "$dir/log")"
    fi
    for t in msl:metal wgsl:wgsl spirv:spv hlsl:hlsl; do
        out=$("$fledge" shader "$f" --target "${t%%:*}" -o "$dir/$n.${t##*:}") || fail "shader $n ${t%%:*}: $(echo "$out" | head -c 600)"
    done
    if [ $metal = 1 ]; then
        xcrun metal -c "$dir/$n.metal" -o "$dir/$n.air" 2>"$dir/log" || fail "xcrun metal $n: $(head -c 600 "$dir/log")"
    fi
    if [ -n "$naga" ]; then
        "$naga" "$dir/$n.wgsl" >"$dir/log" 2>&1 || fail "naga $n: $(head -c 600 "$dir/log")"
    fi
    if have spirv-val; then
        spirv-val "$dir/$n.spv" >"$dir/log" 2>&1 || fail "spirv-val $n: $(head -c 600 "$dir/log")"
    fi
    if have glslangValidator; then
        # every entry point, with its stage
        awk '/^@(vertex|fragment|compute)/ { s = $1; getline; sub(/\(.*/, "", $2); print s, $2 }' "$f" | while read -r s e; do
            case $s in @vertex) st=vert ;; @fragment) st=frag ;; *) st=comp ;; esac
            glslangValidator -D -V -S $st -e "$e" "$dir/$n.hlsl" -o "$dir/$n.$e.spv" >"$dir/log" 2>&1 || echo "FAIL glslang $n $e: $(head -c 600 "$dir/log")"
        done >"$dir/hlsl.log"
        [ -s "$dir/hlsl.log" ] && fail "$(cat "$dir/hlsl.log")"
    fi
    # FLEDGE_TEST_NO_GPU=1: no GPU runs (Intel macOS runners have only a virtual GPU, whose float results differ)
    if [ $metal = 1 ] && [ -f "$here/$n.gpu" ] && [ -z "${FLEDGE_TEST_NO_GPU:-}" ]; then
        python3 "$here/gpu.py" "$fledge" "$dir/metalrun" "$f" "$dir" || fail "gpu $n"
    fi
done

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
if [ $metal = 1 ] && [ -n "$naga" ] && have glslangValidator && have spirv-cross && python3 -c "import numpy" 2>/dev/null; then
    python3 "$real/bench.py" --test >"$dir/real.log" 2>&1 || fail "real shaders on the GPU: $(tail -c 800 "$dir/real.log")"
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
# on the GPU such a struct would be ambiguous
mkdir -p "$dir/gpu2"
cp "$tw/other.fdg" "$dir/gpu2/"
cat >"$dir/gpu2/main.fdg" <<'F'
use other

struct Body {
    pos: vec3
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
case $out in *'"FDG0013"'*"another file has too"*) ;; *) fail "twofiles gpu: $out" ;; esac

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
expect FDG0013 '`print` cannot run' <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3) {
    print(1)
}
F
expect FDG0013 "an array, except a parameter" <<'F'
fn sum(xs: [float]) -> float {
    return xs[0]
}
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    out[0] = sum(out)
}
F
expect FDG0013 "a long" <<'F'
@compute(64)
fn k(@builtin(global_invocation_id) id: uvec3, out: [float]) {
    let x: long = 5
    out[0] = float(x)
}
F
expect FDG0006 "does not work on vec3 and vec2" <<'F'
fn main() {
    let v = vec3(1.0) + vec2(1.0)
}
F
expect FDG0006 "parameter of an inline function" <<'F'
fn main() {
    let w = map([vec2(1.0)], v => v + vec2(2.0))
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
