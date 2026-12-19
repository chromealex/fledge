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
