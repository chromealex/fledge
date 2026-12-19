#!/bin/bash
# fledge init, doctor, lint, completion, and test with --filter, --in, --list, --coverage, --lcov.
# Usage: tests/devtools.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
data=$PWD/tests/devtools
has() { case $1 in *"$2"*) ;; *) fail "$3: no $2 in: $(echo "$1" | head -c 900)" ;; esac; }
hasnt() { case $1 in *"$2"*) fail "$3: $2 in: $(echo "$1" | head -c 900)" ;; esac; }

# ---- init: a program that works in every mode
out=$(cd "$tmp" && "$fledge" init my-app) || fail "init: $out"
has "$out" '"created":["my-app/fledge.toml","my-app/main.fdg","my-app/.gitignore","my-app/AGENTS.md"]' init
grep -q 'name = "my_app"' "$tmp/my-app/fledge.toml" || fail "init: name"
cd "$tmp/my-app" || exit 1
"$fledge" fmt --check main.fdg >/dev/null || fail "init: not formatted"
out=$("$fledge" lint main.fdg) || fail "init: lint: $out"
for m in "" --interpret; do
    has "$("$fledge" test $m main.fdg)" '"passed":1,"failed":0' "init: test $m"
    [ "$("$fledge" run $m main.fdg | tr -d '\r')" = "Hello, world!" ] || fail "init: run $m"
done
for m in "" --release -g; do
    out=$("$fledge" build $m main.fdg) || fail "init: build $m: $out"
    [ "$(./main | tr -d '\r')" = "Hello, world!" ] || fail "init: built with $m"
done
# never over a file
echo mine > main.fdg; rm fledge.toml
out=$("$fledge" init); [ $? = 2 ] || fail "init over main.fdg: $out"
[ "$(cat main.fdg)" = mine ] && [ ! -e fledge.toml ] || fail "init changed something"
rm main.fdg; echo keep > .gitignore; echo mine > AGENTS.md
has "$("$fledge" init .)" '"kept":[".gitignore","AGENTS.md"]' "init with .gitignore"
[ "$(cat .gitignore AGENTS.md)" = $'keep\nmine' ] || fail "init changed .gitignore"
"$fledge" init --x >/dev/null; [ $? = 2 ] || fail "init --x"

# ---- doctor: reads only, shows no values
before=$(find . -type f -exec cksum {} + | sort)
out=$(FLEDGE_SECRET=topsecret FLEDGE_CACHE="$tmp/nocache" "$fledge" doctor) || fail "doctor: $out"
echo "$out" | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d["ok"] and all(c["status"] in ("ok","optional","old") and ("found" in c)==(c["status"]!="optional") and ("fix" in c)==(c["status"]!="ok") for c in d["checks"])' || fail "doctor: JSON: $out"
has "$out" 'FLEDGE_SECRET' "doctor names variables"
hasnt "$out" topsecret "doctor values"
[ ! -e "$tmp/nocache" ] || fail "doctor made the cache folder"
[ "$before" = "$(find . -type f -exec cksum {} + | sort)" ] || fail "doctor changed files"
printf '[package]\nname = "a"\nversion = "0.1.0"\n\n[dependencies]\ngeom = { git = "https://ann:hunter2@example.invalid/geom.git", version = "1.0.0" }\n' > fledge.toml
out=$("$fledge" doctor); [ $? = 1 ] || fail "doctor with a missing package: $out"
has "$out" '"name":"package","status":"missing"' "doctor: package"
has "$out" FDG0027 "doctor: a password in a URL"
hasnt "$out" hunter2 "doctor: password"
printf '[package]\nname = "a"\nversion = "0.1.0"\n\n[dependencies]\ngeom = { git = "https://example.invalid/geom.git", version = "1.0.0" }\n' > fledge.toml
out=$("$fledge" doctor); [ $? = 1 ] || fail "doctor with a package to fetch: $out"
has "$out" '"name":"package","status":"missing"' "doctor: package to fetch"
has "$out" 'fledge fetch' "doctor: package to fetch"
has "$("$fledge" doctor --text)" 'c-compiler' "doctor --text"
if [ -z "$win" ]; then
    out=$(PATH="$tmp/none" "$fledge" doctor); [ $? = 1 ] || fail "doctor without PATH"
    has "$out" '"name":"c-compiler","status":"missing","fix"' "doctor without a compiler"
fi
if [ "$(uname)" = Linux ]; then # a compiler that is too old is a warning: both what is there and what to do
    mkdir "$tmp/old" "$tmp/new"
    printf '#!/bin/sh\necho "cc (Ubuntu 9.4.0-1ubuntu1~20.04.2) 9.4.0"\n' > "$tmp/old/cc"
    printf '#!/bin/sh\necho "Ubuntu clang version 14.0.0-1ubuntu1"\n' > "$tmp/new/cc"
    chmod +x "$tmp/old/cc" "$tmp/new/cc"
    rm fledge.toml
    out=$(PATH="$tmp/old:/bin:/usr/bin" "$fledge" doctor) || fail "doctor with an old compiler: exit code: $out"
    has "$out" '"name":"c-compiler","status":"old","found":"' "doctor with an old compiler"
    has "$out" 'GCC 11 and clang 14' "doctor with an old compiler"
    has "$(PATH="$tmp/old:/bin:/usr/bin" "$fledge" doctor --text)" 'GCC 11 and clang 14' "doctor --text with an old compiler"
    has "$(PATH="$tmp/new:/bin:/usr/bin" "$fledge" doctor)" '"name":"c-compiler","status":"ok"' "doctor with the oldest supported clang"
fi

# ---- choosing tests
cp "$data"/*.fdg "$tmp/"; cd "$tmp" || exit 1
has "$("$fledge" test --list cover.fdg)" '{"name":"lib big","file":"coverlib.fdg","at":"20"}' "--list"
has "$("$fledge" test --filter work cover.fdg)" '"passed":1,"failed":0,"skipped":4}' "--filter"
has "$("$fledge" test --in coverlib.fdg cover.fdg)" '"passed":1,"failed":0,"skipped":4}' "--in"
has "$("$fledge" test --interpret --filter work --filter big cover.fdg)" '"passed":2,"failed":0,"skipped":3}' "two filters"
"$fledge" test --in lib.fdg cover.fdg >/dev/null; [ $? = 2 ] || fail "--in with a part of a name"
out=$("$fledge" test --filter nosuch cover.fdg); [ $? = 2 ] || fail "--filter that fits no test: exit code"
has "$out" '"code":"FDG0031"' "--filter that fits no test"
printf 'fn main() {\n\tprint(1)\n}\n' > untested.fdg
# a program without tests was not tested: an error that says so, in every mode; its list is just empty
for m in "" --interpret --all --coverage --coverage=text "--filter x"; do
    out=$("$fledge" test $m untested.fdg); [ $? = 2 ] || fail "test $m of a file without tests: exit code"
    has "$out" '{"ok":false,"passed":0,"failed":0,"errors":[{"code":"FDG0031"' "test $m of a file without tests"
done
has "$("$fledge" test untested.fdg)" 'fledge run untested.fdg' "test of a file without tests: what to do"
[ "$("$fledge" test --list untested.fdg)" = '{"ok":true,"tests":[]}' ] || fail "--list of a file without tests"

# ---- coverage: the same exact counts in both modes, with threads, generics and tests that stop
for m in "" --interpret; do
    out=$("$fledge" test $m --coverage --lcov o.lcov cover.fdg); [ $? = 1 ] || fail "coverage $m: exit code"
    out=${out#*\"coverage\":}
    [ "$out" = "$(tr -d '\r\n' < "$data/cover.json")" ] || fail "coverage $m: $out"
    grep -v '^SF:' o.lcov | tr -d '\r' > o; tr -d '\r' < "$data/cover.lcov" | cmp -s - o || fail "lcov $m: $(diff "$data/cover.lcov" o)"
done
has "$("$fledge" test --coverage=text cover.fdg)" 'missed: ' "--coverage=text"
hasnt "$("$fledge" test cover.fdg)" coverage "without --coverage"
"$fledge" run --coverage cover.fdg 2>/dev/null | grep -q '"coverage"' && fail "run --coverage"

# the counters change no result
for f in "$data"/../ok/{threads,tasks,generics,contracts,globals,match,values}*.fdg; do
    [ -f "$f" ] || continue
    a=$("$fledge" test "$f" 2>/dev/null | tail -1); b=$("$fledge" test --coverage "$f" 2>/dev/null | tail -1)
    case $b in "${a%\}}",\"coverage\":*) ;; *) fail "coverage changes $f: $a / $(echo "$b" | head -c 400)" ;; esac
done

# ---- lint: each finding is marked `// FDGxxxx` in lint.fdg, and nothing else is found
"$fledge" lint lint.fdg > o; [ $? = 1 ] || fail "lint: exit code"
python3 - lint.fdg o <<'P' || fail "lint: findings"
import json, re, sys
want = {(i, c) for i, l in enumerate(open(sys.argv[1]), 1) for c in re.findall(r"// (FDG21\d\d)", l)}
got = {(int(w["at"].split(":")[0]), w["code"]) for w in json.load(open(sys.argv[2]))["warnings"]}
if want != got:
    print("FAIL missing", sorted(want - got), "not expected", sorted(got - want))
    sys.exit(1)
P
out=$("$fledge" check lint.fdg); hasnt "$out" FDG21 "check gives lint codes"
# fixes keep what the program does
cp lint.fdg fixed.fdg
for m in "" --interpret; do "$fledge" run $m lint.fdg a > before$m 2>&1 || fail "run lint.fdg: $(cat before$m)"; done
"$fledge" lint --fix fixed.fdg > o; grep -q '"fixed":[1-9]' o || fail "lint --fix: $(cat o)"
for m in "" --interpret; do "$fledge" run $m fixed.fdg a 2>&1 | cmp -s - before$m || fail "lint --fix changed the output $m"; done
grep -q '^	noisy(1)' fixed.fdg || fail "lint --fix dropped a call"
grep -q '^use lintload' fixed.fdg || fail "lint --fix dropped a module that does something"
out=$("$fledge" lint --skip FDG2101,2102,2103,2104,2105,2106,2107,2108,2109 lint.fdg) || fail "lint --skip: $out"
"$fledge" lint --skip 9999 lint.fdg >/dev/null; [ $? = 2 ] || fail "lint --skip of an unknown code"
has "$("$fledge" lint lintload.fdg lint.fdg)" '{"ok":false,"checked":2,"programs":[{"ok":false,"file":"lint.fdg"' "lint of two programs"
echo 'fn main() { print(x) }' > e.fdg; out=$("$fledge" lint e.fdg); [ $? = 1 ] && has "$out" FDG0005 "lint with an error"

# ---- completion: every command of the help, in scripts that the shells accept
cmds=$("$fledge" --help | sed -nE 's/^  fledge ([a-z][a-z|]+)( .*|$)/\1/p' | tr '|' '\n' | sort -u)
for s in bash zsh fish powershell; do
    "$fledge" completion $s > c.$s || fail "completion $s"
    for c in $cmds; do grep -qw -- "$c" c.$s || fail "completion $s: no $c"; done
done
"$fledge" completion tcsh >/dev/null; [ $? = 2 ] || fail "completion tcsh"
cat > try.bash <<'B'
source c.bash
try() { COMP_WORDS=(fledge "$@"); COMP_CWORD=$#; _fledge; echo $(printf "%s\n" "${COMPREPLY[@]}" | LC_ALL=C sort); }
try li; try lint --f; try spec generi; try explain FDG2101; try check lint.f; try test --cov
B
out=$(bash try.bash | tr -d '\r')
[ "$out" = $'lint lint.fdg lintlib.fdg lintload.fdg\n--fix\ngenerics\nFDG2101\nlint.fdg\n--coverage --coverage=text' ] || fail "bash completion: $out"
command -v zsh >/dev/null || echo "SKIP zsh completion: no zsh"
command -v zsh >/dev/null && { out=$(zsh -n c.zsh 2>&1) || fail "zsh: $out"; }
command -v fish >/dev/null || echo "SKIP fish completion: no fish"
command -v fish >/dev/null && { out=$(fish -n c.fish 2>&1) || fail "fish: $out"; }
if command -v pwsh >/dev/null; then
    cat > try.ps1 <<'P'
Get-Content -Raw c.powershell | Invoke-Expression
foreach ($l in 'fledge lin', 'fledge lint --f', 'fledge spec generi') {
    (([System.Management.Automation.CommandCompletion]::CompleteInput($l, $l.Length, $null)).CompletionMatches | ForEach-Object { $_.CompletionText }) -join ' '
}
P
    out=$(pwsh -NoProfile -File try.ps1 2>&1 | tr -d '\r')
    [ "$out" = $'lint lint.fdg lintlib.fdg lintload.fdg\n--fix\ngenerics' ] || fail "PowerShell completion: $out"
else
    echo "SKIP PowerShell completion: no pwsh"
fi

[ $bad = 0 ] && echo "devtools ok"
exit $bad
