#!/bin/bash
# Packages (EXPERIMENTAL, spec/packages.md): add, remove, update, fetch, vendor, hash, lock and hash checks, git and
# file indexes, minimal version selection, `use` of package files. Only local git repositories in a temp folder.
# Usage: tests/packages.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
# Windows: native programs and Git Bash name a folder the same way (C:/...), so that no path is translated
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' MSYS2_ENV_CONV_EXCL='*';; esac
command -v git > /dev/null || { echo "SKIP packages: no git"; exit 0; }
command -v curl > /dev/null || { echo "SKIP packages: no curl"; exit 0; }
dir=$(mktemp -d)
dir=$(cd "$dir" && pwd -P)
[ -n "$win" ] && dir=$(cygpath -m "$dir")
file="file://$dir"; [ -n "$win" ] && file="file:///$dir"
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_TOKEN FLEDGE_OFFLINE
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
bad=0
fail() { echo "FAIL $*"; bad=1; }
# $1 name, then the command; its JSON must have "ok":true
ok() { local n=$1; shift; out=$("$@" 2> "$dir/err") || { fail "$n: $out $(cat "$dir/err")"; return 1; }; case $out in *'"ok":true'*) ;; *) fail "$n: $out";; esac; }
# the command must fail with a message that has $2
no() { local n=$1 want=$2; shift 2; out=$("$@" 2>&1) && fail "$n: should fail: $out"; case $out in *"$want"*) ;; *) fail "$n: wanted '$want': $out";; esac; }
repo() { mkdir -p "$dir/src/$1" && cd "$dir/src/$1" && git init -q; }
commit() { git add -A && git commit -qm "$1" && [ -z "$2" ] || git tag "$2"; }

# packages: vecs 1.0.0 and 1.1.0; geom 0.3.0 needs vecs 1.0.0 by git; geom has a second file
repo vecs
printf '[package]\nname = "vecs"\nversion = "1.0.0"\n' > fledge.toml
printf 'fn dot(a: int, b: int) -> int {\n\treturn a * b\n}\n' > vecs.fdg
commit one v1.0.0
printf 'fn dot(a: int, b: int) -> int {\n\treturn a * b\n}\n\nfn twice(a: int) -> int {\n\treturn a * 2\n}\n' > vecs.fdg
sed -i.bak 's/1.0.0/1.1.0/' fledge.toml && rm fledge.toml.bak
commit two v1.1.0
repo geom
printf '[package]\nname = "geom"\nversion = "0.3.0"\n\n[dependencies]\nvecs = { git = "%s", version = "1.0.0" }\n' "$dir/src/vecs" > fledge.toml
printf 'use vecs\nuse shapes\n\nfn area(w: int, h: int) -> int {\n\treturn vecs.dot(w, h) + shapes.zero()\n}\n' > geom.fdg
printf 'fn zero() -> int {\n\treturn 0\n}\n' > shapes.fdg
commit one v0.3.0

# 1. add a git package (newest tag); its dependency comes too; `use geom` and `use geom/shapes` work
mkdir -p "$dir/app" && cd "$dir/app"
printf 'use geom\nuse geom/shapes\n\nfn main() {\n\tprint(geom.area(3, 4) + shapes.zero())\n}\n' > main.fdg
ok add "$fledge" add "$dir/src/geom"
grep -q 'geom = { git = ".*", version = "0.3.0" }' fledge.toml || fail "add: fledge.toml: $(cat fledge.toml)"
grep -q 'hash = "sha256-' fledge.lock && grep -q 'rev = "[0-9a-f]\{40\}"' fledge.lock || fail "add: fledge.lock: $(cat fledge.lock)"
[ "$("$fledge" run main.fdg)" = 12 ] || fail "run with a package: $("$fledge" run main.fdg)"
[ "$("$fledge" run --interpret main.fdg)" = 12 ] || fail "interpret with a package"
"$fledge" build --release main.fdg -o "$dir/app/bin" > "$dir/log" 2>&1 && [ "$("$dir/app/bin")" = 12 ] || fail "build --release with a package: $(cat "$dir/log")"
# from a subfolder too
mkdir -p sub && printf 'use geom\n\nfn main() {\n\tprint(geom.area(1, 1))\n}\n' > sub/m.fdg
[ "$("$fledge" run sub/m.fdg)" = 1 ] || fail "run from a subfolder: $("$fledge" run sub/m.fdg)"

# 2. the hash is the same as `fledge hash` of the folder and as sha256sum of the sorted files
h=$(grep -A6 'id = "vecs"' fledge.lock | sed -n 's/^hash = "\(.*\)"/\1/p')
cd "$dir/src/vecs" && git checkout -q v1.0.0
case $("$fledge" hash .) in *"$h"*) ;; *) fail "hash of the folder differs from the lock: $("$fledge" hash .) $h";; esac
if command -v shasum > /dev/null; then
    want="sha256-$(for f in $(git ls-files | LC_ALL=C sort); do printf '%s  %s\n' "$(shasum -a 256 "$f" | cut -c1-64)" "$f"; done | shasum -a 256 | cut -c1-64)"
    [ "$want" = "$h" ] || fail "hash is not sha256 of the sha256sum lines: $want $h"
fi
git checkout -q main
cd "$dir/app"

# 3. minimal version selection: asking vecs 1.1.0 directly raises it for geom too
ok "add vecs@v1.1.0" "$fledge" add "$dir/src/vecs@v1.1.0"
[ "$(grep -c '^\[\[package\]\]' fledge.lock)" = 2 ] || fail "one vecs in the lock: $(cat fledge.lock)"
grep -q 'version = "1.1.0"' fledge.lock || fail "mvs picked 1.1.0"
printf 'use geom\nuse vecs\n\nfn main() {\n\tprint(vecs.twice(geom.area(2, 2)))\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = 8 ] || fail "run after mvs"

# 4. remove; then `use vecs` is an error that says so; geom still has its vecs
ok remove "$fledge" remove vecs
grep -q '^vecs' fledge.toml && fail "remove left fledge.toml: $(cat fledge.toml)"
grep -q 'version = "1.0.0"' fledge.lock || fail "after remove vecs goes back to 1.0.0: $(cat fledge.lock)"
case $("$fledge" check main.fdg) in *FDG0005*) ;; *) fail "use of a removed package";; esac

# 5. update: a new compatible tag of geom is taken; an incompatible one is not
cd "$dir/src/geom" && sed -i.bak 's/0.3.0/0.3.1/' fledge.toml && rm fledge.toml.bak && commit fix v0.3.1
sed -i.bak 's/0.3.1/0.4.0/' fledge.toml && rm fledge.toml.bak && commit big v0.4.0
cd "$dir/app"
ok update "$fledge" update
grep -q 'version = "0.3.1"' fledge.toml || fail "update to 0.3.1: $(cat fledge.toml)"

# 6. offline: with everything in the cache, fetch and builds need no source
mv "$dir/src" "$dir/src.away"
rm -rf "$FLEDGE_HOME/pkg"
ok "fetch offline from the mirror" "$fledge" fetch --offline
printf 'use geom\n\nfn main() {\n\tprint(geom.area(2, 3))\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = 6 ] || fail "run offline"
mv "$dir/src.away" "$dir/src"

# 7. --locked; a fledge.toml that changed is an error for the compiler and for fetch --locked
ok "fetch --locked" "$fledge" fetch --locked
cp fledge.toml fledge.toml.keep
sed -i.bak 's/0.3.1/0.3.0/' fledge.toml && rm fledge.toml.bak
no "fetch --locked after a change" "does not match" "$fledge" fetch --locked
case $("$fledge" check main.fdg) in *"changed since"*) ;; *) fail "check with a stale lock: $("$fledge" check main.fdg)";; esac
mv fledge.toml.keep fledge.toml

# 8. hashes: a changed cache is fetched again; a wrong hash in the lock is refused
geomdir=$(ls -d "$FLEDGE_HOME"/pkg/* | while read d; do [ -f "$d/geom.fdg" ] && echo "$d"; done | head -1)
echo "// changed" >> "$geomdir/geom.fdg"
ok "fetch repairs the cache" "$fledge" fetch
grep -q changed "$geomdir/geom.fdg" && fail "cache was not repaired"
cp fledge.lock lock.keep
other='s/sha256-0/sha256-@/g; s/sha256-[1-9a-f]/sha256-0/g; s/sha256-@/sha256-1/g' # another hash of the right form
sed -i.bak "$other" fledge.lock && rm fledge.lock.bak
rm -rf "$FLEDGE_HOME/pkg"
no "wrong hash" "hash mismatch" "$fledge" fetch
cp lock.keep fledge.lock
# a lock that cannot be read is refused by every command and stays as it is: resolving again would drop its hashes
broken() { # NAME SED-SCRIPT
    sed "$2" lock.keep > fledge.lock; cp fledge.lock lock.broken
    for c in fetch update "fetch --offline" "fetch --locked" vendor "remove geom"; do no "$1, $c" "fledge.lock" "$fledge" $c; done
    cmp -s fledge.lock lock.broken || fail "$1: fledge.lock was rewritten: $(cat fledge.lock)"
    case $("$fledge" check main.fdg) in *FDG0005*fledge.lock*) ;; *) fail "$1, check: $("$fledge" check main.fdg)";; esac
}
broken "short hash" 's/^\(hash = "sha256-.\{20\}\).*"/\1"/'
broken "hash in capitals" '/^hash/y/abcdef/ABCDEF/'
broken "hash with a path" 's/^hash = .*/hash = "sha256-..\/..\/x"/'
broken "no hash" '/^hash/d'
broken "empty hash" 's/^hash = .*/hash = ""/'
broken "bad package name" 's/^name = .*/name = "Not a name"/'
broken "bad id" 's/^id = .*/id = "Not a name"/'
broken "unknown version" 's/^version = "1"/version = "2"/'
broken "not TOML" 's/^\[\[package\]\]/[[package/'
printf '\n[[package]]\nid = "geom"\nname = "geom"\nsource = "x"\nhash = "sha256-%064d"\n' 0 >> lock.keep
broken "the same id twice" ''
rm -f lock.keep lock.broken
rm -f fledge.lock; ok "fetch without a lock resolves" "$fledge" fetch

# 9. vendor: deps/ is used and checked; a changed vendored file is an error of fetch
ok vendor "$fledge" vendor
[ -f deps/geom/geom.fdg ] || fail "vendor: $(ls deps)"
rm -rf "$FLEDGE_HOME"
[ "$("$fledge" run main.fdg)" = 6 ] || fail "run vendored without cache"
echo "// x" >> deps/geom/shapes.fdg
no "changed vendored file" "fledge vendor" "$fledge" fetch --offline
ok "vendor writes deps again" "$fledge" vendor
grep -q "// x" deps/geom/shapes.fdg && fail "vendor did not repair deps"
ls -d deps/.fledge* > /dev/null 2>&1 && fail "vendor left temporary folders: $(ls -A deps)"
ok "fetch --offline after vendor" "$fledge" fetch --offline
rm -rf deps

# json and reflect work for types of a package
repo typed && printf '[package]\nname = "typed"\nversion = "1.0.0"\n' > fledge.toml && printf 'use json\nuse more\n\nstruct P {\n\tx: int\n\tsub: more.Q\n}\n\nfn twice(s: str) -> str {\n\tlet p = json.read(P, s)??P { x: 0, sub: more.Q { y: 0 } }\n\tp.x *= 2\n\treturn json.write(p)\n}\n' > typed.fdg && printf 'struct Q {\n\ty: int\n}\n' > more.fdg && commit one v1.0.0
mkdir -p "$dir/app7" && cd "$dir/app7"
ok "add typed" "$fledge" add "$dir/src/typed"
printf 'use typed\nuse json\n\nfn main() {\n\tprint(typed.twice("{\\"x\\":4,\\"sub\\":{\\"y\\":1}}"))\n\tprint(json.write(typed.P { x: 1, sub: json.read(typed.P, "{\\"x\\":1,\\"sub\\":{\\"y\\":7}}")?.sub }))\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = '{"x":8,"sub":{"y":1}}
{"x":1,"sub":{"y":7}}' ] || fail "json of types of a package: $("$fledge" run main.fdg)"
cd "$dir/app"

# 10. pins: a tag that is no version, a commit; links are refused
cd "$dir/src/vecs" && git tag stable v1.0.0 && rev=$(git rev-parse v1.1.0)
mkdir -p "$dir/app2" && cd "$dir/app2"
ok "add @tag" "$fledge" add "$dir/src/vecs@stable"
grep -q 'tag = "stable"' fledge.toml || fail "pin by tag: $(cat fledge.toml)"
ok "add @rev" "$fledge" add "$dir/src/vecs@$rev" --as v2
grep -q "v2 = { git = .*rev = \"$rev\"" fledge.toml || fail "pin by rev: $(cat fledge.toml)"
no "std name" "standard module" "$fledge" add "$dir/src/vecs" --as json
repo evil && printf 'fn x() -> int {\n\treturn 1\n}\n' > evil.fdg && git add -A && git update-index --add --cacheinfo "120000,$(printf /etc/passwd | git hash-object -w --stdin),pw" && git commit -qm one && git tag v1.0.0
cd "$dir/app2"
no "symlink" "symbolic link" "$fledge" add "$dir/src/evil"
no "ext url" "neither a git URL" "$fledge" add 'ext::sh -c touch% /tmp/pwned'

# the name of a package is a name
repo named && printf '[package]\nname = "Not a name"\nversion = "1.0.0"\n' > fledge.toml && printf 'fn x() -> int {\n\treturn 1\n}\n' > named.fdg && commit one v1.0.0
mkdir -p "$dir/app6" && cd "$dir/app6"
printf '[package]\nname = "app"\n\n[dependencies]\nnamed = { git = "%s", version = "1.0.0" }\n' "$dir/src/named" > fledge.toml
for c in fetch vendor update; do no "bad package name, $c" "a package cannot be called" "$fledge" $c; done
[ "$(ls)" = fledge.toml ] || fail "a package with a bad name left files: $(ls)"

# 11. an index: one JSON file per package; as a folder (file://, like raw HTTPS) and as a git repository
cd "$dir/src/vecs"
e1=$("$fledge" hash "$dir/src/vecs@v1.0.0" | sed 's/.*"entry":\({.*}\)}$/\1/')
e2=$("$fledge" hash "$dir/src/vecs@v1.1.0" | sed 's/.*"entry":\({.*}\)}$/\1/')
case $e1 in *'"hash":"sha256-'*) ;; *) fail "hash gives an entry: $e1";; esac
mkdir -p "$dir/index/packages"
printf '{"name":"vecs","description":"small vectors","versions":[%s,%s]}\n' "$e1" "$e2" > "$dir/index/packages/vecs.json"
printf '{}\n' > "$dir/index/config.json"
printf '[{"name":"vecs","description":"small vectors","version":"1.1.0"}]\n' > "$dir/index/search.json"
mkdir -p "$dir/app3" && cd "$dir/app3"
export FLEDGE_INDEX="$file/index"
ok "add from index" "$fledge" add vecs@1.0.0
grep -q '^vecs = "1.0.0"' fledge.toml || fail "index dep line: $(cat fledge.toml)"
printf 'use vecs\n\nfn main() {\n\tprint(vecs.dot(5, 6))\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = 30 ] || fail "run index package"
ok update "$fledge" update
grep -q '^vecs = "1.1.0"' fledge.toml || fail "update from index: $(cat fledge.toml)"
case $("$fledge" search vector) in *'"name":"vecs"'*) ;; *) fail "search: $("$fledge" search vector)";; esac
# The program must still build from the lock when both the index and source disappear.
cp fledge.lock "$dir/index.lock" || exit 1
mv "$dir/index" "$dir/index-away" && mv "$dir/src/vecs" "$dir/vecs-away" || exit 1
ok "locked index fetch offline" "$fledge" fetch --locked --offline
# Only 1.1.0 has twice. Use it to check which version the compiler picked.
printf 'use vecs\n\nfn main() {\n\tprint(vecs.twice(7))\n}\n' > main.fdg
FLEDGE_OFFLINE=1 "$fledge" build --release main.fdg -o "$dir/app3/bin" > "$dir/log" 2>&1 &&
    [ "$("$dir/app3/bin")" = 14 ] || fail "offline build from the index lock: $(cat "$dir/log")"
cmp -s "$dir/index.lock" fledge.lock || fail "offline build changed the index lock"
mv "$dir/vecs-away" "$dir/src/vecs" && mv "$dir/index-away" "$dir/index" || exit 1
# yanked versions are not picked by add or update
sed 's/"yanked":false}]}/"yanked":true}]}/' "$dir/index/packages/vecs.json" > "$dir/y" && mv "$dir/y" "$dir/index/packages/vecs.json"
mkdir -p "$dir/app4" && cd "$dir/app4"
ok "add skips yanked" "$fledge" add vecs
grep -q '^vecs = "1.0.0"' fledge.toml || fail "yanked picked: $(cat fledge.toml)"
# an index entry whose hash is not that of the source is refused
cd "$dir/app4" && rm -rf "$FLEDGE_HOME/pkg" fledge.lock
cp "$dir/index/packages/vecs.json" "$dir/vecs.keep"
sed "$other" "$dir/vecs.keep" > "$dir/y" && cp "$dir/y" "$dir/index/packages/vecs.json"
no "index hash mismatch" "hash mismatch" "$fledge" fetch
sed 's/sha256-../sha256-/g' "$dir/vecs.keep" > "$dir/index/packages/vecs.json"
no "index hash that is none" "no SHA-256" "$fledge" fetch
sed 's/"hash":"[^"]*"/"hash":""/g' "$dir/vecs.keep" > "$dir/index/packages/vecs.json"
no "index hash that is empty" "no SHA-256" "$fledge" fetch
# the same index as a git repository
printf '{"name":"vecs","versions":[%s,%s]}\n' "$e1" "$e2" > "$dir/index/packages/vecs.json"
cd "$dir/index" && git init -q && commit index
mkdir -p "$dir/app5" && cd "$dir/app5"
export FLEDGE_INDEX="git+$dir/index"
ok "add from git index" "$fledge" add vecs
grep -q '^vecs = "1.1.0"' fledge.toml || fail "git index: $(cat fledge.toml)"
no "unknown package" "no package" "$fledge" add nosuch
unset FLEDGE_INDEX

# 12. publish to a git index prints the entry for a pull request; nothing is sent anywhere
cd "$dir/src/vecs" && git remote add origin "$dir/src/vecs" && git checkout -q v1.1.0
out=$(FLEDGE_INDEX="git+$dir/index" "$fledge" publish 2>&1)
case $out in *'"entry":{"version":"1.1.0","git":'*'"tag":"v1.1.0"'*'"hash":"sha256-'*) ;; *) fail "publish entry: $out";; esac
git checkout -q main

# 13. Keep the project made with a35a95af (add ../scales@v1.0.0, then vendor).
# The new compiler has no access to the producer's Git repos, index or package cache.
fixture="$here/data/package-v1"
mkdir "$dir/consumer" && cp -R "$fixture" "$dir/consumer/app" && cd "$dir/consumer/app" || exit 1
export FLEDGE_HOME="$dir/empty-home" FLEDGE_INDEX="git+../index" FLEDGE_OFFLINE=1
ok "old lock with vendored dependencies" "$fledge" fetch --locked --offline
case $out in *'"packages":2'*) ;; *) fail "expected two packages: $out";; esac
case $out in *'"fetched":[]'*) ;; *) fail "expected only vendored files: $out";; esac
ok "check old project" "$fledge" check main.fdg
[ "$("$fledge" run main.fdg)" = 42 ] || fail "run old project"
[ "$("$fledge" run --interpret main.fdg)" = 42 ] || fail "interpret old project"
"$fledge" build --release main.fdg -o "$dir/old-app" > "$dir/log" 2>&1 &&
    [ "$("$dir/old-app")" = 42 ] || fail "build old project: $(cat "$dir/log")"
diff -r "$fixture" . || fail "offline build changed the old project"

# Even a parseable lock with a different spelling must survive --locked byte for byte.
printf '# consumer note\n' >> fledge.lock
cp fledge.lock "$dir/expected.lock" || exit 1
ok "locked fetch preserves comments" "$fledge" fetch --locked --offline
cmp "$dir/expected.lock" fledge.lock || fail "locked fetch rewrote the lock"
printf '// changed\n' >> deps/units/units.fdg
no "changed transitive package" FDG0026 "$fledge" fetch --locked --offline
cmp "$dir/expected.lock" fledge.lock || fail "failed fetch rewrote the lock"

[ $bad = 0 ] && echo "packages: all passed"
exit $bad
