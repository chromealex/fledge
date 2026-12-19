#!/bin/bash
# WebAssembly builds (experimental, spec/wasm.md): each test file of tests/ok built with --target wasm32-wasi
# and run by wasmtime, and with --target wasm32-browser and run by node through the glue; the output must be
# that of `fledge run`. Needs wasi-sdk (WASI_SDK_PATH or the usual places) and wasmtime; node for the browser.
# Usage: tests/wasm.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
if ! command -v wasmtime >/dev/null; then echo "SKIP wasm: no wasmtime"; exit 0; fi
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
printf 'fn main() {\n\tprint("hi")\n}\n' >"$tmp/hi.fdg"
if "$fledge" build --target wasm32-wasi "$tmp/hi.fdg" -o "$tmp/hi.wasm" 2>&1 | grep -q "no wasi-sdk found"; then echo "SKIP wasm: no wasi-sdk"; exit 0; fi
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
node=$(command -v node)

# Files that need what wasm32 lacks. The build must fail with FDG0017, which names the module.
unsupported="channels ffi growth reach rings shared shared_data tasks thread_values std_audio std_image std_llm std_process std_rounding std_terminal std_window value_enum_copies"
# Files that build but differ, with the reason. Each line: name, then why.
differs="
io reads /dev/null, which WASI has not
f32 sinf and cosf of wasi-libc (musl) round some values differently from those of the system
"
n=0
nofiles=
for f in tests/ok/*.fdg; do
	name=$(basename "$f" .fdg)
	python3 tools/tests_to_main.py "$f" "$tmp/$name.fdg"
	if [[ " $unsupported " == *" $name "* ]]; then
		out=$("$fledge" build --target wasm32-wasi "$tmp/$name.fdg" -o "$tmp/$name.wasm" 2>&1)
		[[ "$out" == *FDG0017* ]] || fail "$name: expected FDG0017, got: $(head -c 300 <<<"$out")"
		continue
	fi
	grep -q "^$name " <<<"$differs" && continue
	"$fledge" run "$tmp/$name.fdg" >"$tmp/want" 2>&1
	for target in wasm32-wasi wasm32-browser; do
		[ "$target" = wasm32-browser ] && [ -z "$node" ] && continue
		# the browser glue has no files
		[ "$target" = wasm32-browser ] && grep -q '"/tmp/\|fs\.temp' "$f" && { nofiles="$nofiles $name"; continue; }
		if ! "$fledge" build --target $target "$tmp/$name.fdg" -o "$tmp/$name-$target.wasm" >"$tmp/log" 2>&1; then
			fail "$target $name: $(head -c 600 "$tmp/log")"
			continue
		fi
		if [ $target = wasm32-wasi ]; then
			(cd "$tmp" && wasmtime run -W timeout=120s --dir /tmp "$name-$target.wasm") >"$tmp/got" 2>&1
		else
			(cd "$tmp" && "$node" "$name-$target.mjs") >"$tmp/got" 2>&1
		fi
		cmp -s "$tmp/want" "$tmp/got" || fail "$target $name: output differs from run: $(diff "$tmp/want" "$tmp/got" | head -6)"
		n=$((n + 1))
	done
done

# a runtime error: the same JSON and exit code 101
printf 'fn main() {\n\tlet a = [1, 2]\n\tlet i = len(a) + 3\n\tprint(a[i])\n}\n' >"$tmp/err.fdg"
"$fledge" build --target wasm32-wasi "$tmp/err.fdg" -o "$tmp/err.wasm" >/dev/null || fail "build err.fdg"
wasmtime run "$tmp/err.wasm" >"$tmp/out" 2>&1
code=$?
[ $code = 101 ] && grep -q '"FDG1001"' "$tmp/out" || fail "runtime error: exit $code, $(cat "$tmp/out")"
# arguments
printf 'fn main() {\n\tprint(join(args(), " "))\n}\n' >"$tmp/args.fdg"
"$fledge" build --target wasm32-browser "$tmp/args.fdg" -o "$tmp/args.wasm" >/dev/null || fail "build args.fdg"
[ -n "$node" ] && { out=$("$node" "$tmp/args.mjs" x "y z"); [ "$out" = "x y z" ] || fail "browser args: $out"; }
"$fledge" build --target wasm32-wasi "$tmp/args.fdg" -o "$tmp/args.wasm" >/dev/null
out=$(cd "$tmp" && wasmtime run args.wasm x "y z")
[ "$out" = "x y z" ] || fail "wasi args: $out"
# a module that wasm lacks: FDG0017 names it
printf 'use http\n\nfn main() {\n\tprint("x")\n}\n' >"$tmp/net.fdg"
out=$("$fledge" build --target wasm32-wasi "$tmp/net.fdg" 2>&1)
[[ "$out" == *FDG0017*"use http"* ]] || fail "use http: $out"
out=$("$fledge" build --target wasm64 "$tmp/hi.fdg" 2>&1)
[[ "$out" == *"no build target"* ]] || fail "unknown target: $out"

echo "wasm: $n builds ran; FDG0017:$unsupported; differ:$(awk 'NF{printf " %s", $1}' <<<"$differs"); no files in the browser:$nofiles"
[ $bad = 0 ] && echo "wasm tests passed"
exit $bad
