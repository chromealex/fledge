#!/bin/bash
# The website (tools/site.py, .github/workflows/pages.yml): builds it into a temp folder and checks every internal
# link and that the search index covers every standard module and FDG code (tests/site/check.py). With the
# playground built (FLEDGE_PLAY_WASM, else tools/play/build.sh when wasi-sdk and the Rust target wasm32-wasip1 are
# here), every example of /play runs in node through the page's WASI and must print what `fledge run --interpret`
# prints; with Playwright and a Chromium (no downloads), /play and /bench run in headless Chromium too.
# Usage: tests/site.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }

# the playground: given, or built when the tools are here
wasm=${FLEDGE_PLAY_WASM:-}
if [ -z "$wasm" ]; then
	sdk=${WASI_SDK_PATH:-$(ls -d /opt/wasi-sdk "$HOME"/.local/share/wasi-sdk-* "$HOME"/wasi-sdk-* 2>/dev/null | tail -1)}
	if [ -n "$sdk" ] && [ -x "$sdk/bin/clang" ] && command -v rustup >/dev/null && rustup target list --installed 2>/dev/null | grep -q wasm32-wasip1; then
		if WASI_SDK_PATH=$sdk bash tools/play/build.sh "$tmp/wasm" >"$tmp/log" 2>&1; then wasm=$tmp/wasm/fledge-play.wasm; else fail "tools/play/build.sh: $(grep -m 5 -A5 error "$tmp/log" || tail -5 "$tmp/log")"; fi
	else
		echo "SKIP play: no fledge-play.wasm (set FLEDGE_PLAY_WASM, or WASI_SDK_PATH and rustup target add wasm32-wasip1)"
	fi
fi
python3 tools/site.py "$tmp/www" ${wasm:+--wasm "$wasm"} >"$tmp/log" 2>&1 || { fail "tools/site.py: $(tail -5 "$tmp/log")"; exit 1; }
python3 tests/site/check.py "$tmp/www" . || fail "links or search index"
# release.yml refuses the tag of a final version while the site is marked as a preview
mkdir -p "$tmp/tag/tools"
sed -n '/- name: the website is ready for the release$/,/^          fi$/p' .github/workflows/release.yml | sed '1,2d' >"$tmp/tag/step"
for c in "v1.0.0 True 1" "v1.0.0 False 0" "v1.0.0-rc.1 True 0"; do
	read -r tag preview want <<<"$c"
	echo "PREVIEW = $preview" >"$tmp/tag/tools/site.py"
	(cd "$tmp/tag" && GITHUB_REF_TYPE=tag GITHUB_REF_NAME=$tag bash -e step >out 2>&1); st=$?
	[ -s "$tmp/tag/step" ] && [ $st = "$want" ] || fail "release.yml with tag $tag and PREVIEW = $preview: exit $st, want $want"
done
[ -n "$wasm" ] || exit $bad
command -v node >/dev/null || { echo "SKIP play: no node"; exit $bad; }
echo "fledge-play.wasm: $(wc -c <"$wasm" | tr -d ' ') bytes"

# every example in node, through the WASI of the page, against the interpreter of this fledge
python3 - "$tmp" "$fledge" <<'X' || bad=1
import json, os, subprocess, sys
tmp, fledge = sys.argv[1:]
ex = json.load(open(f"{tmp}/www/play/examples.json"))
glue = f"{tmp}/www/play/fledge-play.mjs"
bad = 0
def native(mode, path):
    r = subprocess.run([fledge, mode, "--interpret", path], capture_output=True, text=True)
    return r.returncode, r.stdout, r.stderr
for k, e in enumerate(ex):
    path = f"{tmp}/main.fdg"
    open(path, "w").write(e["code"])
    r = subprocess.run(["node", glue, e["mode"]], input=e["code"], capture_output=True, text=True, timeout=120)
    code, out, err = native(e["mode"], path)
    got, want = r.stdout.replace('"file":"main.fdg",', ""), out.replace(f'"file":{json.dumps(path)},', "")
    if e["mode"] == "test":  # the playground lists every test; compare the counts and the failures
        g, w = json.loads(got), json.loads(want)
        same = (g["ok"], g["passed"], g["failed"]) == (w["ok"], w["passed"], w["failed"]) and [t for t in g["tests"] if not t["ok"]] == w.get("tests", [])
    else:
        same = got == want
    if not same or r.returncode != code:
        print(f"FAIL play example {k} ({e['name']}): exit {r.returncode}, want {code}\n--- got\n{r.stdout[:800]}{r.stderr[:400]}\n--- want\n{out[:800]}")
        bad = 1
# what the browser lacks: a clear error, not a crash
for prog, mode in [('use http\nfn main() {\n\tprint(1)\n}\n', "run"), ('fn main() {\n\tprint(read_file("/etc/hosts"))\n}\n', "run")]:
    r = subprocess.run(["node", glue, mode], input=prog, capture_output=True, text=True, timeout=120)
    if "FDG0017" not in r.stdout and "FDG1014" not in r.stdout + r.stderr:
        print(f"FAIL play: {prog!r} gave exit {r.returncode}: {r.stdout[:300]} {r.stderr[:300]}")
        bad = 1
# the tests of tests/ok: each file passes, or needs what the browser lacks (FDG0017, files) or another machine
import concurrent.futures, glob
def ok(f):
    if os.path.basename(f) in ("conditional.fdg", "io.fdg"):  # ask for arm64 or x86_64, and for files
        return None
    r = subprocess.run(["node", glue, "test"], input=open(f, encoding="utf-8").read(), capture_output=True, text=True, timeout=300)
    try:
        j = json.loads(r.stdout)
    except ValueError:
        return f"exit {r.returncode}: {(r.stdout + r.stderr)[:400]}"
    if any(e["code"] == "FDG0017" for e in j.get("errors", [])):
        return "lacks"
    failed = [t for t in j.get("tests", []) if not t["ok"] and "No such file or directory" not in json.dumps(t)]
    return json.dumps(failed or j["errors"])[:600] if failed or "errors" in j else None
files = sorted(glob.glob("tests/ok/*.fdg"))
with concurrent.futures.ThreadPoolExecutor(4) as pool:
    res = dict(zip(files, pool.map(ok, files)))
for f, r in res.items():
    if r and r != "lacks":
        print(f"FAIL play {f}: {r}")
        bad = 1
lacks = [f for f, r in res.items() if r == "lacks"]
if len(lacks) * 2 > len(files):
    print(f"FAIL play: {len(lacks)} of {len(files)} files of tests/ok need what the browser lacks")
    bad = 1
print(f"play: {len(ex)} examples and {len(files) - len(lacks)} files of tests/ok in node")
sys.exit(bad)
X

# the page itself in headless Chromium: hello world, the program of the README, and one more example
pw=${PLAYWRIGHT_CORE:-$(ls -d "$HOME"/.npm/_npx/*/node_modules/playwright-core 2>/dev/null | head -1)}
chrome=${CHROMIUM:-$(ls -d "$HOME"/Library/Caches/ms-playwright/chromium-*/chrome-mac*/*.app/Contents/MacOS/* "$HOME"/.cache/ms-playwright/chromium-*/chrome-linux*/chrome 2>/dev/null | tail -1)}
if [ -z "$pw" ] || [ -z "$chrome" ]; then
	echo "SKIP play in a browser: no Playwright or Chromium (set PLAYWRIGHT_CORE and CHROMIUM)"
	exit $bad
fi
python3 - "$tmp" >"$tmp/cases.json" <<'X'
import json, sys
ex = json.load(open(f"{sys.argv[1]}/www/play/examples.json"))
want = ["Hello, world", "From the README", "Count words with a map"]
cases = [{"example": k, "mode": e["mode"], "name": e["name"]} for k, e in enumerate(ex) if e["name"] in want]
assert len(cases) == len(want), [e["name"] for e in ex]
print(json.dumps(cases))
X
node tests/site/play.mjs "$pw" "$chrome" "$tmp/www" "$tmp/cases.json" >"$tmp/got" 2>&1 || fail "play in Chromium: $(head -c 1500 "$tmp/got")"
python3 - "$tmp/got" "$tmp" "$fledge" <<'X' || bad=1
import json, subprocess, sys
ex = {e["name"]: e for e in json.load(open(f"{sys.argv[2]}/www/play/examples.json"))}
def readme(r):  # what this fledge prints; a file without main runs its tests
    if r["mode"] == "test":
        return '"passed": 1' in r["out"] and '"failed": 0' in r["out"] and r["exit"] == 0
    open(f"{sys.argv[2]}/main.fdg", "w").write(ex["From the README"]["code"])
    w = subprocess.run([sys.argv[3], "run", "--interpret", f"{sys.argv[2]}/main.fdg"], capture_output=True, text=True)
    return w.stdout and (r["out"], r["exit"]) == (w.stdout, w.returncode)
got = [json.loads(l) for l in open(sys.argv[1]) if l.startswith("{")]
want = {
    "Hello, world": lambda r: r["out"] == "Hello, world!\n" and r["exit"] == 0,
    "From the README": readme,
    "Count words with a map": lambda r: r["out"].startswith("the: 3\n") and r["exit"] == 0,
}
bad = 0
for name, ok in want.items():
    r = next((g for g in got if g.get("name") == name), None)
    if not r or not ok(r):
        print(f"FAIL play in Chromium, {name}: {r}")
        bad = 1
if not bad:
    print(f"play in Chromium: {', '.join(want)}")
sys.exit(bad)
X
exit $bad
