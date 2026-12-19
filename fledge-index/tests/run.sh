#!/bin/bash
# Runs tools/validate.fdg on pull requests that should pass and ones that should fail, and builds the site.
# Everything is local: package repositories are made in a temp folder. Needs fledge and git.
# Usage: tests/run.sh [path to fledge]
here=$(cd "$(dirname "$0")/.." && pwd -P)
fledge=${1:-$(command -v fledge)}
[ -x "$fledge" ] || { echo "usage: tests/run.sh PATH-TO-FLEDGE"; exit 2; }
export FLEDGE="$fledge"
dir=$(mktemp -d)
dir=$(cd "$dir" && pwd -P)
# Windows: native programs and Git Bash name a folder the same way (C:/...), so that no path is translated
case $(uname -s) in MINGW* | MSYS*) export MSYS2_ARG_CONV_EXCL='*' MSYS2_ENV_CONV_EXCL='*'; dir=$(cygpath -m "$dir"); here=$(cygpath -m "$here"); export FLEDGE=$(cygpath -m "$fledge") ;; esac
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
# the tools are compiled once
"$fledge" build "$here/tools/validate.fdg" -o "$dir/validate" > "$dir/log" 2>&1 || { echo "FAIL build validate: $(cat "$dir/log")"; exit 1; }
bad=0
fail() { echo "FAIL $*"; bad=1; }

# packages: hello 1.0.0 and 1.1.0 (needs nothing); greet 0.1.0 needs hello 1.0.0
pkg() { mkdir -p "$dir/src/$1" && cd "$dir/src/$1" && { [ -d .git ] || git init -q; }; }
pkg hello
printf '[package]\nname = "hello"\nversion = "1.0.0"\n' > fledge.toml
printf 'fn hi() -> str {\n\treturn "hi"\n}\n' > hello.fdg
git add -A && git commit -qm one && git tag v1.0.0
sed -i.b 's/1.0.0/1.1.0/' fledge.toml && rm fledge.toml.b && git commit -qam two && git tag v1.1.0
git tag v9.9.9 v1.0.0
pkg greet
printf '[package]\nname = "greet"\nversion = "0.1.0"\n\n[dependencies]\nhello = "1.0.0"\n' > fledge.toml
printf 'use hello\n\nfn greet() -> str {\n\treturn hello.hi()\n}\n' > greet.fdg
git add -A && git commit -qm one && git tag v0.1.0
entry() { "$fledge" hash "$1" | sed 's/.*"entry":\({.*}\)}$/\1/'; }
h1=$(entry "$dir/src/hello@v1.0.0")
h2=$(entry "$dir/src/hello@v1.1.0")
g1=$(entry "$dir/src/greet@v0.1.0")
case $h1 in *'"hash":"sha256-'*) ;; *) echo "FAIL fledge hash gives no entry: $h1"; exit 1;; esac

# an index folder: $1 name, then files as NAME=JSON
index() {
    local d="$dir/idx/$1"; shift
    rm -rf "$d" && mkdir -p "$d/packages"
    for f in "$@"; do printf '%s\n' "${f#*=}" > "$d/packages/${f%%=*}.json"; done
}
pass() { out=$("$dir/validate" "$dir/idx/$2" "$dir/idx/$3" --allow-local 2>&1) || fail "$1 should pass: $out"; }
reject() { out=$("$dir/validate" "$dir/idx/$2" "$dir/idx/$3" --allow-local 2>&1) && fail "$1 should fail"; case $out in *"$4"*) ;; *) fail "$1: wanted '$4': $out";; esac; }

hello1="hello={\"name\":\"hello\",\"description\":\"says hi\",\"versions\":[$h1]}"
hello12="hello={\"name\":\"hello\",\"description\":\"says hi\",\"versions\":[$h1,$h2]}"
index empty
index base "$hello1"

# pull requests that pass
pass "new package" base empty
index v2 "$hello12"
pass "new version" v2 base
index dep "$hello1" "greet={\"name\":\"greet\",\"versions\":[$g1]}"
pass "package with a dependency" dep base
yank=$(printf '%s' "$h1" | sed 's/"yanked":false/"yanked":true/')
index yank "hello={\"name\":\"hello\",\"description\":\"says hi\",\"versions\":[$yank]}"
pass "yank" yank base

# pull requests that fail
index h "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h2" | sed 's/"hash":"sha256-[0-9a-f]*"/"hash":"sha256-0000000000000000000000000000000000000000000000000000000000000000"/')]}"
reject "changed hash" h empty "hash"
index r "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h2" | sed 's/"rev":"[0-9a-f]*"/"rev":"0000000000000000000000000000000000000000"/')]}"
reject "wrong rev" r empty "is commit"
index t "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h1" | sed 's/"tag":"v1.0.0"/"tag":"v9.9.9"/; s/"version":"1.0.0"/"version":"9.9.9"/')]}"
reject "tag of another version" t empty "has version 1.0.0"
index n "hello={\"name\":\"other\",\"versions\":[$h1]}"
reject "name differs from file" n empty "name must be"
index bn "Hello-X={\"name\":\"Hello-X\",\"versions\":[]}"
reject "bad file name" bn empty "lower-case"
index s "json={\"name\":\"json\",\"versions\":[]}"
reject "standard module name" s empty "standard module"
index rm "hello={\"name\":\"hello\",\"description\":\"says hi\",\"versions\":[]}"
reject "removed version" rm base "may not be removed"
index ch "hello={\"name\":\"hello\",\"description\":\"says hi\",\"versions\":[$(printf '%s' "$h1" | sed 's/"tag":"v1.0.0"/"tag":"v9.9.9"/')]}"
reject "changed version" ch base "may not change"
reject "removed package" empty base "may not be removed"
index ud "greet={\"name\":\"greet\",\"versions\":[$g1]}"
reject "unknown dependency" ud empty "not in the index"
index dup "hello={\"name\":\"hello\",\"versions\":[$h1,$h1]}"
reject "duplicate version" dup empty "twice"
index nj "hello={\"name\":"
reject "not json" nj empty "not a JSON object"
index uk "hello={\"name\":\"hello\",\"owner\":\"me\",\"versions\":[$h1]}"
reject "unknown key" uk empty "unknown key"
index bv "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h1" | sed 's/"version":"1.0.0"/"version":"1.0"/')]}"
reject "bad version text" bv empty "MAJOR.MINOR.PATCH"
index cap "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h1" | sed 's/"yanked"/"capabilities":["net"],"yanked"/')]}"
reject "capabilities that fledge.toml does not have" cap empty "capabilities differ"
index ucap "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h1" | sed 's/"yanked"/"capabilities":["network"],"yanked"/')]}"
reject "unknown capability" ucap empty "array of names out of"
pkg sneaky
printf '[package]\nname = "sneaky"\nversion = "1.0.0"\n' > fledge.toml
printf 'fn text() -> str {\n\treturn read_file("notes.txt")\n}\n' > sneaky.fdg
git add -A && git commit -qm one && git tag v1.0.0
index sn "sneaky={\"name\":\"sneaky\",\"versions\":[$(entry "$dir/src/sneaky@v1.0.0")]}"
reject "a capability that is used but not declared" sn empty "FDG0028"
printf '[package]\nname = "sneaky"\nversion = "1.1.0"\ncapabilities = "read"\n' > fledge.toml
git commit -qam two && git tag v1.1.0
index sn "sneaky={\"name\":\"sneaky\",\"versions\":[$(entry "$dir/src/sneaky@v1.1.0")]}"
pass "the same, declared" sn empty
out=$("$dir/validate" "$dir/idx/v2" "$dir/idx/base" 2>&1) && fail "local git URL without --allow-local"
case $out in *"https://"*) ;; *) fail "local URL message: $out";; esac
index mt "hello={\"name\":\"hello\",\"versions\":[$(printf '%s' "$h2" | sed 's/"tag":"v1.1.0"/"tag":"v7.0.0"/')]}"
reject "missing tag" mt empty "cannot fetch"

# the site: search.json has the newest version that is not yanked
mkdir -p "$dir/idx/v2/site" && cp "$here/site/index.html" "$dir/idx/v2/site/"
"$fledge" run "$here/tools/site.fdg" "$dir/idx/v2" "$dir/site" > "$dir/log" 2>&1 || fail "site: $(cat "$dir/log")"
grep -q '"name":"hello","description":"says hi","version":"1.1.0"' "$dir/site/search.json" || fail "search.json: $(cat "$dir/site/search.json")"
[ -f "$dir/site/index.html" ] && [ -f "$dir/site/packages/hello.json" ] || fail "site files"

# the client reads this index as a git repository and as a folder
cp -r "$dir/idx/dep" "$dir/gitidx" && cd "$dir/gitidx" && git init -q && git add -A && git commit -qm index
mkdir -p "$dir/app" && cd "$dir/app"
FLEDGE_INDEX="git+$dir/gitidx" "$fledge" add greet > "$dir/log" 2>&1 || fail "client add from the index: $(cat "$dir/log")"
printf 'use greet\n\nfn main() {\n\tprint(greet.greet())\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = hi ] || fail "run a package of the index"

# the real index of this repository is valid
out=$("$dir/validate" "$here" 2>&1) || fail "this index: $out"

[ $bad = 0 ] && echo "fledge-index: all passed"
exit $bad
