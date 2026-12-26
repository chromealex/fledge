#!/bin/bash
# COM interop (spec/bind.md): an object written in Fledge called through its vtable (every system), the bindings
# that `fledge bind` writes from Windows metadata (when the metadata is there, as in CI), and on Windows the
# Direct3D 12 example on the WARP adapter: a triangle and a compute shader, checked by their pixels and numbers.
# Usage: tests/com.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac

"$fledge" spec com | grep -q '^# com: COM objects' || fail "spec com"

# the bindings in the repository are what fledge bind writes now
winmd=${FLEDGE_WINMD:-}
if [ -z "$winmd" ] && { [ -n "$CI" ] || [ -f "$HOME/.cache/fledge-winmd/windows-bindgen-0.66.0/Windows.Win32.winmd" ]; }; then
	winmd=$(bash "$here/../tools/winmd.sh") || fail "tools/winmd.sh"
fi
if [ -n "$winmd" ]; then
	for b in tests/com examples/d3d12; do
		mkdir -p "$dir/$b"
		cp "$here/../$b/bind.sh" "$dir/$b/"
		FLEDGE="$fledge" WINMD="$winmd" bash "$dir/$b/bind.sh" > "$dir/bind.log" 2>&1 || { fail "bind $b: $(cat "$dir/bind.log")"; continue; }
		for f in "$dir/$b"/*.fdg "$dir/$b"/*.c; do
			cmp -s "$f" "$here/../$b/${f##*/}" || fail "$b/${f##*/} differs from what fledge bind writes now: run bash $b/bind.sh"
		done
	done
	# errors of the generator
	"$fledge" bind "$dir/x.fdg" --winmd "$winmd" NoSuchThing > "$dir/out" 2>&1
	grep -q '`NoSuchThing` is not in the metadata' "$dir/out" || fail "bind unknown name: $(cat "$dir/out")"
	# overloads (the second CreateBitmap of ID2D1DeviceContext), a base method declared again, a text as the result,
	# an array whose count is a size_t
	"$fledge" bind "$dir/x.fdg" --winmd "$winmd" ID2D1DeviceContext IDWriteFontFace3 StrPBrkW StrPBrkA IModelMethod > "$dir/out" 2>&1 || fail "bind overloads: $(cat "$dir/out")"
	"$fledge" check "$dir/x.fdg" > "$dir/out" 2>&1 || fail "check overloads: $(cat "$dir/out")"
	for f in ID2D1DeviceContext_CreateBitmap ID2D1DeviceContext_CreateBitmap2 IDWriteFontFace3_GetMetrics IDWriteFontFace3_GetMetrics2; do
		[ "$(grep -c "^fn $f(" "$dir/x.fdg")" = 1 ] || fail "bind overloads: $f is not there once"
	done
	# a type that differs per processor is the one of x64, with the types nested in it
	"$fledge" bind "$dir/x.fdg" --winmd "$winmd" CONTEXT > "$dir/out" 2>&1 || fail "bind CONTEXT: $(cat "$dir/out")"
	grep -B1 '^struct CONTEXT {' "$dir/x.fdg" | grep -q '^// 1232 bytes' && grep -q '^	Rip: u64' "$dir/x.fdg" || fail "CONTEXT is not the one of x64: $(grep -B1 '^struct CONTEXT {' "$dir/x.fdg")"
else
	echo "SKIP bindings check: no Windows.Win32.winmd (bash tools/winmd.sh downloads it)"
fi

# an ISequentialStream written in Fledge, called through the generated wrappers
cd "$here/com" || exit 1
"$fledge" run main.fdg > "$dir/out" 2>&1 && cmp -s "$dir/out" want.txt || { fail "run com"; diff "$dir/out" want.txt; }
for mode in "" --release; do
	"$fledge" build $mode main.fdg -o "$dir/com" > "$dir/log" 2>&1 || { fail "build $mode com: $(cat "$dir/log")"; continue; }
	"$dir/com" > "$dir/out" 2>&1 && cmp -s "$dir/out" want.txt || { fail "build $mode com"; diff "$dir/out" want.txt; }
done

# Direct3D 12 on WARP
if [ -n "$win" ]; then
	cd "$here/../examples/d3d12" || exit 1
	"$fledge" test shaders.fdg > "$dir/log" 2>&1 || fail "test shaders.fdg: $(cat "$dir/log")"
	"$fledge" shader shaders.fdg --target hlsl -o "$dir/shaders.hlsl" > "$dir/log" 2>&1 || fail "shader hlsl: $(cat "$dir/log")"
	"$fledge" run triangle.fdg "$(cygpath -m "$dir/shaders.hlsl")" > "$dir/out" 2>&1 || fail "run triangle: $(cat "$dir/out")"
	grep -q '^ok$' "$dir/out" || fail "run triangle: $(cat "$dir/out")"
	cat "$dir/out"
	for mode in "" --release; do
		"$fledge" build $mode triangle.fdg -o "$dir/tri.exe" > "$dir/log" 2>&1 || { fail "build $mode triangle: $(cat "$dir/log")"; continue; }
		"$dir/tri.exe" "$(cygpath -m "$dir/shaders.hlsl")" > "$dir/out" 2>&1 && grep -q '^ok$' "$dir/out" || fail "build $mode triangle: $(cat "$dir/out")"
	done
else
	echo "SKIP Direct3D 12: not Windows"
fi
exit $bad
