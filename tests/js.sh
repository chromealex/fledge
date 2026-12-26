#!/bin/bash
# JavaScript interop (experimental, spec/interop.md): tests/js/interop.fdg built for wasm32-browser and run by node
# through its glue (imports, exports, texts, arrays, handles, callbacks, promises); the generated bindings are up
# to date; webgl and webgpu check; the triangles of examples/web drawn in headless Chromium, pixels checked.
# Needs wasi-sdk and node; Chromium through Playwright where installed (PLAYWRIGHT_CORE, CHROMIUM or the caches).
# Usage: tests/js.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

python3 tools/webidl.py --check || fail "generated bindings"
# native builds and run refuse JavaScript
out=$("$fledge" run tests/js/interop.fdg 2>&1)
[[ "$out" == *FDG0017* ]] || fail "run of a program with JavaScript: $(head -c 300 <<<"$out")"
for m in js webgl webgpu; do
	printf 'use %s\nfn main() {\n}\n' "$m" >"$tmp/use_$m.fdg"
	"$fledge" check "$tmp/use_$m.fdg" >"$tmp/out" 2>&1 || fail "check use $m: $(head -c 600 "$tmp/out")"
done

# the glue converts by the types of Fledge: one JavaScript function has one signature
printf 'export const show = a => {};\n' >"$tmp/two.js"
printf 'link "two.js"\nextern fn ints(a: [int]) = "show"\nextern fn floats(a: [f64]) = "show"\nfn main() {}\n' >"$tmp/two.fdg"
out=$("$fledge" check "$tmp/two.fdg" 2>&1)
[[ "$out" == *FDG0006*"JavaScript function \`show\` is declared elsewhere with other types"* ]] || fail "one JavaScript function with two signatures: $(head -c 400 <<<"$out")"
printf 'link "two.js"\nextern fn a(a: [int]) = "show"\nextern fn b(a: [int]) = "show"\nfn main() {}\n' >"$tmp/two.fdg"
"$fledge" check "$tmp/two.fdg" >"$tmp/out" 2>&1 || fail "the same signature twice: $(head -c 400 "$tmp/out")"

node=$(command -v node)
if [ -z "$node" ]; then echo "SKIP js: no node"; exit $bad; fi
printf 'fn main() {\n\tprint("hi")\n}\n' >"$tmp/hi.fdg"
if "$fledge" build --target wasm32-browser "$tmp/hi.fdg" -o "$tmp/hi.wasm" 2>&1 | grep -q "no wasi-sdk found" && [ -z "$WASI_SDK_PATH" ]; then echo "SKIP js: no wasi-sdk"; exit $bad; fi

# interop in node
mkdir "$tmp/i"
cp tests/js/interop.fdg tests/js/interop.js tests/js/driver.mjs "$tmp/i/"
echo '{"type": "module"}' >"$tmp/i/package.json" # interop.js is an ES module for node too
out=$("$fledge" build --target wasm32-browser "$tmp/i/interop.fdg" -o "$tmp/i/interop.wasm" 2>&1)
if [ $? -ne 0 ]; then
	fail "build interop: $(head -c 2000 <<<"$out")"
else
	(cd "$tmp/i" && node driver.mjs) >"$tmp/got" 2>&1
	diff tests/js/interop.out "$tmp/got" >"$tmp/diff" || fail "interop output: $(head -40 "$tmp/diff")"
fi
# a wasm32-wasi build has no JavaScript
out=$("$fledge" build --target wasm32-wasi "$tmp/i/interop.fdg" -o "$tmp/i/x.wasm" 2>&1)
[[ "$out" == *FDG0017* ]] || fail "wasm32-wasi with JavaScript: $(head -c 300 <<<"$out")"

# the triangles: build, then draw them in headless Chromium
mkdir "$tmp/web"
cp examples/web/*.fdg examples/web/index.html "$tmp/web/"
"$fledge" shader "$tmp/web/tri_shader.fdg" --target wgsl -o "$tmp/web/tri.wgsl" >"$tmp/out" 2>&1 || fail "wgsl: $(head -c 600 "$tmp/out")"
"$fledge" shader "$tmp/web/tri_shader.fdg" --target webgl2 --entry vs -o "$tmp/web/tri.vert" >"$tmp/out" 2>&1 &&
	"$fledge" shader "$tmp/web/tri_shader.fdg" --target webgl2 --entry fs -o "$tmp/web/tri.frag" >>"$tmp/out" 2>&1 || fail "webgl2: $(head -c 600 "$tmp/out")"
progs="webgl_triangle webgpu_triangle"
for p in webgl_triangle webgpu_triangle; do
	"$fledge" build --target wasm32-browser "$tmp/web/$p.fdg" -o "$tmp/web/$p.wasm" >"$tmp/out" 2>&1 || fail "build $p: $(head -c 2000 "$tmp/out")"
done

# Playwright and a Chromium it can start, without downloading anything
pw=${PLAYWRIGHT_CORE:-$(ls -d "$HOME"/.npm/_npx/*/node_modules/playwright-core 2>/dev/null | head -1)}
chrome=${CHROMIUM:-$(ls -d "$HOME"/Library/Caches/ms-playwright/chromium-*/chrome-mac*/*.app/Contents/MacOS/* "$HOME"/.cache/ms-playwright/chromium-*/chrome-linux*/chrome 2>/dev/null | tail -1)}
if [ -z "$pw" ] || [ -z "$chrome" ]; then
	echo "SKIP js browser: no Playwright or Chromium (set PLAYWRIGHT_CORE and CHROMIUM)"
	exit $bad
fi
for p in $progs; do
	node tests/js/browser.mjs "$pw" "$chrome" "$tmp/web" "$p" >"$tmp/got" 2>&1 || { fail "browser $p: $(head -c 1500 "$tmp/got")"; continue; }
	if grep -q "^no WebGPU" "$tmp/got"; then echo "SKIP $p: $(head -1 "$tmp/got")"; continue; fi
	python3 - "$tmp/got" "$p" <<'X' || fail "pixels of $p: $(cat "$tmp/got")"
import sys
px = {}
for line in open(sys.argv[1]):
    w = line.split()
    if len(w) == 5:
        px[w[0]] = [int(x) for x in w[1:]]
want = {"corner": (0, 0, 0), "red": (1, 0, 0), "green": (0, 1, 0), "blue": (0, 0, 1)}
ok = len(px) == 5 and all(px[k][3] == 255 for k in px)
for k, (r, g, b) in want.items():
    p = px.get(k, [0, 0, 0, 0])
    # the strong channel high, the others low (colours blend towards the middle)
    ok &= all((v > 150) if c else (v < 90) for v, c in zip(p, (r, g, b))) if k != "corner" else p[:3] == [0, 0, 0]
m = px.get("middle", [0, 0, 0])
ok &= all(30 < v < 200 for v in m[:3])
print(sys.argv[2], "pixels", "ok" if ok else "wrong", px)
sys.exit(0 if ok else 1)
X
done
exit $bad
