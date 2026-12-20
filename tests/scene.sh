#!/bin/bash
# One scene, drawn off screen by every graphics API with the same data and the same shaders (tests/scene/scene.fdg and
# shaders.fdg): meshes with a depth buffer, textures with mip levels, the shadow map of a directional light, instances,
# a transparent object, and tone mapping of an HDR target. Each API has a host program in Fledge:
#   metal     macOS                      metal.fdg, use objc
#   vulkan    macOS (MoltenVK), Linux    vulkan.fdg, use vk
#   d3d12     Windows (WARP)             d3d12.fdg, use com
#   webgl2    a Chromium                 web_gl.fdg, use webgl
#   webgpu    a Chromium                 web_gpu.fdg, use webgpu
#   gles      Android over adb with FLEDGE_ADB=1; on macOS the libraries of the Android emulator     android.fdg, EGL
# The picture is read back and compared with tests/scene/reference.png, and check.fdg looks for the shadow, the glass, the
# hidden box, the far floor, the instances and the tone mapping. Every API also draws the scene broken in six ways, and
# each time the check about that must fail. What a machine lacks prints SKIP; for the APIs in SCENE_NEED it is a failure.
# SCENE_OUT=DIR keeps the pictures in DIR/API. Usage: tests/scene.sh [path to fledge] [api...]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
[ -e "$fledge" ] || fledge=$fledge.exe
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
shift
[ -n "$SCENE_OUT" ] && mkdir -p "$SCENE_OUT" && SCENE_OUT=$(cd "$SCENE_OUT" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
os=$(uname -s)
case $os in
Darwin) apis="metal vulkan webgl2 webgpu gles" ;;
Linux) apis="vulkan webgl2 webgpu gles" ;;
*) apis="d3d12" ;;
esac
[ $# -gt 0 ] && apis=$*

fail() { echo "FAIL $api: $*"; bad=1; }
skip() { case " $SCENE_NEED " in *" $api "*) fail "needed here, but $*" ;; *) echo "SKIP $api: $*" ;; esac; }
# the files of a host program in a folder of its own, which is also the current one
enter() { mkdir -p "$dir/$api/out" && cd "$dir/$api" && cp "$here"/scene/*.fdg "$here"/scene/*.c .; }
shader() { "$fledge" shader shaders.fdg --target "$1" -o "$2" >log 2>&1 || fail "shaders to $1: $(head -c 1500 log)"; }
# the pictures in out/
check() {
	"$fledge" run check.fdg out "$here/scene/reference.png" >checks 2>&1 || bad=1
	sed "s/^/$api: /" checks
	[ -n "$SCENE_OUT" ] && mkdir -p "$SCENE_OUT/$api" && cp out/*.png "$SCENE_OUT/$api/"
}
# what a host printed, in log: its device, and whether it drew
drawn() {
	grep -v '^picture ' log | grep '^device' | sed "s/^/$api: /"
	if grep -q '^SKIP' log; then skip "$(sed -n 's/^SKIP: //p' log)"; return 1; fi
	grep -q '^drawn\|^done' log || { fail "$(cut -c1-400 log | grep -v '^picture ' | head -c 3000)"; return 1; }
}

metal() {
	xcrun --show-sdk-path >/dev/null 2>&1 || { skip "no macOS SDK"; return; }
	python3 "$here/../tools/objc_bindgen.py" $(cat "$here/scene/metal.args") -o mtl.fdg 2>log || { fail "objc_bindgen: $(cat log)"; return; }
	shader msl scene.metal
	"$fledge" run metal.fdg scene.metal out >log 2>&1
	drawn && check
}

vulkan() {
	# Linux CI (or no /dev/dri): lavapipe only, as tests/vk.sh
	if [ "$os" = Linux ] && { [ -n "$CI" ] || [ ! -e /dev/dri ]; } && [ -z "$VK_DRIVER_FILES$VK_ICD_FILENAMES" ]; then
		lvp=$(ls /usr/share/vulkan/icd.d/lvp_icd*.json 2>/dev/null | head -1)
		[ -n "$lvp" ] && export VK_DRIVER_FILES="$lvp" VK_ICD_FILENAMES="$lvp"
	fi
	cp "$here/vk/triangle.fdg" .
	shader spirv scene.spv
	"$fledge" run vulkan.fdg scene.spv out >log 2>&1
	grep -q '^validation:' log && fail "$(grep validation: log | head -5)"
	drawn && check
}

d3d12() {
	local arch=x64
	if gcc -dumpmachine | grep -q '^aarch64-'; then arch=arm64; fi
	local dxc=${DXC:-$(ls "/c/Program Files (x86)/Windows Kits/10"/bin/10.*/"$arch"/dxc.exe 2>/dev/null | sort -V | tail -1)} e options
	[ -n "$dxc" ] || { skip "no dxc.exe of a Windows SDK"; return; }
	cp "$here"/../examples/d3d12/{triangle.fdg,d3d.fdg,d3d.c} .
	shader hlsl scene.hlsl
	mkdir dxil
	# the first lines say how to compile each entry point
	tr -d '\r' <scene.hlsl | sed -n 's|^// \([a-z_0-9A-Z]*\): dxc |\1 |p' >entries
	while read -r e options; do
		"$dxc" -nologo $options -Fo "dxil/$e.dxil" scene.hlsl >log 2>&1 </dev/null || fail "dxc $e: $(head -c 1500 log)"
	done <entries
	"$fledge" run d3d12.fdg dxil out >log 2>&1
	drawn && check
}

# PROGRAM SHADERS TARGET; FLEDGE_BROWSER_ARGS: options for the browser
web() {
	local node chrome
	node=$(command -v node) || node=$(ls /opt/homebrew/opt/node*/bin/node 2>/dev/null | tail -1)
	[ -n "$node" ] || { skip "no node"; return; }
	chrome=${CHROMIUM:-$(ls -d "$HOME"/Library/Caches/ms-playwright/chromium-*/chrome-mac*/*.app/Contents/MacOS/* "$HOME"/.cache/ms-playwright/chromium-*/chrome-linux*/chrome 2>/dev/null | tail -1)}
	[ -n "$chrome" ] || chrome=$(command -v google-chrome || command -v chromium)
	[ -n "$chrome" ] || { skip "no Chromium (CHROMIUM names one)"; return; }
	cp "$here/../examples/web/page.fdg" .
	shader "$3" "$2"
	"$fledge" build --target wasm32-browser "$1.fdg" -o "$1.wasm" >log 2>&1 || {
		if grep -q "no wasi-sdk found" log; then skip "no wasi-sdk"; else fail "build: $(head -c 2000 log)"; fi
		return
	}
	local options=${FLEDGE_BROWSER_ARGS:-"--enable-unsafe-webgpu --ignore-gpu-blocklist"}
	[ "$os" = Darwin ] && [ -z "$FLEDGE_BROWSER_ARGS" ] && options="$options --use-angle=metal"
	"$node" "$here/scene/browser.mjs" "$chrome" . "$1" $options >log 2>&1
	if grep -q '^no WebGPU' log; then skip "$(grep '^no WebGPU' log)"; return; fi
	drawn && "$fledge" run unpack.fdg log out && check
}
webgl2() { web web_gl scene.glsl webgl2; }
webgpu() { web web_gpu scene.wgsl wgsl; }

gles() {
	# gl.fdg with the functions of gles.fdg in place of the modules webgl and js
	sed -e 's/webgl\./gles./g; s/js\.to_bool/gles.to_bool/; /^use js$/d' -e 's/^use webgl$/use gles/' "$here/scene/gl.fdg" >gl.fdg
	shader webgl2 scene.glsl
	local libs=${FLEDGE_GLES_DIR:-$HOME/Library/Android/sdk/emulator/lib64/gles_angle} target
	if [ -n "$FLEDGE_ADB" ]; then
		target=$(adb shell getprop ro.product.cpu.abi | tr -d '\r')
		case $target in arm64-v8a) target=aarch64 ;; esac
		"$fledge" build --release --target "$target-linux-android" android.fdg -o scene >log 2>&1 || { fail "build: $(head -c 2000 log)"; return; }
		adb push scene scene.glsl /data/local/tmp/ >log 2>&1 || { fail "adb push: $(cat log)"; return; }
		adb shell "cd /data/local/tmp && chmod 755 scene && ./scene scene.glsl; rm -f scene scene.glsl" 2>&1 | tr -d '\r' >log
	elif [ -e "$libs/libEGL.dylib" ] || [ -e "$libs/libEGL.so" ]; then
		"$fledge" build --release android.fdg -o scene >log 2>&1 || { fail "build: $(head -c 2000 log)"; return; }
		FLEDGE_GLES_DIR=$libs ./scene scene.glsl >log 2>&1
	else
		skip "no Android device (FLEDGE_ADB=1) and no FLEDGE_GLES_DIR"
		return
	fi
	drawn && "$fledge" run unpack.fdg log out && check
}

for api in $apis; do
	enter
	$api
	cd "$here" || exit 1
done
exit $bad
