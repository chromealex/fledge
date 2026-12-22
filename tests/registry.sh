#!/bin/bash
# The registry server (registry/main.fdg, EXPERIMENTAL) with the client: publish, fetch, search, yank, tokens and
# owners, hash checks, and bad requests. Runs the server on a free local port; no other network.
# Usage: tests/registry.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
# Windows: native programs and Git Bash name a folder the same way (C:/...), so that no path is translated
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' MSYS2_ENV_CONV_EXCL='*';; esac
command -v curl > /dev/null || { echo "SKIP registry: no curl"; exit 0; }
dir=$(mktemp -d)
dir=$(cd "$dir" && pwd -P)
[ -n "$win" ] && { dir=$(cygpath -m "$dir"); here=$(cygpath -m "$here"); }
pid=
trap '[ -n "$pid" ] && { kill $pid; wait $pid; } 2> /dev/null; rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_TOKEN FLEDGE_OFFLINE
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
bad=0
fail() { echo "FAIL $*"; bad=1; }
ok() { local n=$1; shift; out=$("$@" 2> "$dir/err") || { fail "$n: $out $(cat "$dir/err")"; return 1; }; case $out in *'"ok":true'*) ;; *) fail "$n: $out";; esac; }
no() { local n=$1 want=$2; shift 2; out=$("$@" 2>&1) && fail "$n: should fail: $out"; case $out in *"$want"*) ;; *) fail "$n: wanted '$want': $out";; esac; }

"$fledge" build --release "$here/../registry/main.fdg" -o "$dir/registry" > "$dir/log" 2>&1 || case $(cat "$dir/log") in
    *FDG0009*) echo "SKIP registry: a C library is missing: $(tail -3 "$dir/log")"; exit 0 ;;
    *) echo "FAIL cannot build the registry: $(tail -3 "$dir/log")"; exit 1 ;;
esac
data="$dir/data"
alice=$("$dir/registry" token alice --data "$data")
bob=$("$dir/registry" token bob --data "$data")
grep -q "$alice" "$data/tokens" && fail "a token is stored in clear"
"$dir/registry" serve --port 0 --data "$data" > "$dir/server.out" 2>&1 &
pid=$!
for _ in $(seq 100); do [ -s "$data/port" ] && break; sleep 0.1; done
port=$(cat "$data/port" 2> /dev/null)
[ -n "$port" ] || { fail "server did not start: $(cat "$dir/server.out")"; exit 1; }
base="http://127.0.0.1:$port"
export FLEDGE_INDEX="$base/"

# a package: hello 1.0.0
mkdir -p "$dir/hello" && cd "$dir/hello"
printf '[package]\nname = "hello"\nversion = "1.0.0"\n' > fledge.toml
printf 'fn greet(n: str) -> str {\n\treturn "hi " + n\n}\n' > hello.fdg
mkdir -p lib && printf 'fn two() -> int {\n\treturn 2\n}\n' > lib/two.fdg
# publish sends what git tracks
git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm one

# 1. tokens: none, a wrong one, then the owner
no "publish without token" "FLEDGE_TOKEN" "$fledge" publish
FLEDGE_TOKEN=nope no "publish with a bad token" "401" "$fledge" publish
FLEDGE_TOKEN=$alice ok publish "$fledge" publish
FLEDGE_TOKEN=$alice no "publish twice" "409" "$fledge" publish
sed -i.bak 's/1.0.0/1.1.0/' fledge.toml && rm fledge.toml.bak
FLEDGE_TOKEN=$bob no "publish a name of another user" "403" "$fledge" publish
FLEDGE_TOKEN=$alice ok "publish 1.1.0" "$fledge" publish

# 2. the client takes it from the registry; the index is the same JSON as a git index
mkdir -p "$dir/app" && cd "$dir/app"
ok "add from registry" "$fledge" add hello@1.0.0
printf 'use hello\nuse hello/lib/two\n\nfn main() {\n\tprint(hello.greet("ann") + str(two.two()))\n}\n' > main.fdg
[ "$("$fledge" run main.fdg)" = "hi ann2" ] || fail "run registry package: $("$fledge" run main.fdg)"
grep -q "dl = \"$base/dl/hello/1.0.0\"" fledge.lock || fail "lock dl: $(cat fledge.lock)"
curl -s "$base/packages/hello.json" | grep -q '"versions":\[{"version":"1.0.0","dl":"dl/hello/1.0.0","hash":"sha256-' || fail "index entry: $(curl -s "$base/packages/hello.json")"
curl -s -D - -o /dev/null "$base/dl/hello/1.0.0" | grep -qi '^x-fledge-hash: sha256-' || fail "dl hash header"
case $("$fledge" search hel) in *'"name":"hello"'*'"version":"1.1.0"'*) ;; *) fail "search: $("$fledge" search hel)";; esac
case $(curl -s "$base/api/v1/search?q=nothing") in '[]') ;; *) fail "search miss";; esac

# 3. yank: not picked by add, still fetched where locked; undo
FLEDGE_TOKEN=$bob no "yank by another user" "403" "$fledge" yank hello@1.1.0
FLEDGE_TOKEN=$alice ok yank "$fledge" yank hello@1.1.0
mkdir -p "$dir/app2" && cd "$dir/app2"
ok "add skips yanked" "$fledge" add hello
grep -q '^hello = "1.0.0"' fledge.toml || fail "yanked picked: $(cat fledge.toml)"
FLEDGE_TOKEN=$alice ok "yank --undo" "$fledge" yank hello@1.1.0 --undo
ok update "$fledge" update
grep -q '^hello = "1.1.0"' fledge.toml || fail "update after undo: $(cat fledge.toml)"

# 4. hashes: a claimed hash that is not that of the files is refused; changed files on the server are refused
files=$(printf '{"hello.fdg":"%s"}' "$(printf 'fn x() -> int {\n\treturn 1\n}\n' | base64 | tr -d '\n')")
body=$(printf '{"name":"hello","entry":{"version":"2.0.0","hash":"sha256-%064d","deps":{}},"files":%s}' 0 "$files")
case $(curl -s -H "Authorization: Bearer $alice" --data-binary "$body" "$base/api/v1/publish") in *"hash mismatch"*) ;; *) fail "server took a wrong hash";; esac
cd "$dir/app" && rm -rf "$FLEDGE_HOME/pkg"
f="$data/files/hello/1.0.0.json"
sed 's/"hello.fdg":"/"hello.fdg":"Ly8g/' "$f" > "$dir/x" && cp "$f" "$dir/keep" && cp "$dir/x" "$f"
no "changed download" "hash mismatch" "$fledge" fetch
cp "$dir/keep" "$f"
ok "fetch again" "$fledge" fetch

# 5. bad requests: the server answers each with an error and keeps running
post() { curl -s -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $alice" --data-binary "$1" "$base/api/v1/publish"; }
for b in '' 'x' '{' '[]' '{"name":1}' '{"name":"../x","entry":{"version":"1.0.0"}}' '{"name":"a","entry":{"version":"01.0.0"}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":{"../zz.fdg":"eA=="}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":{"/etc/zz.fdg":"eA=="}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":[]}' \
    '{"name":"com1","entry":{"version":"1.0.0"}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":{"zz.fdg":"eA==","a/NUL.txt":"eA=="}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":{"zz.fdg":"eA==","A":"eA==","a":"eA=="}}' \
    '{"name":"zz","entry":{"version":"1.0.0","hash":"h"},"files":{"zz.fdg":"eA==","deps/x.fdg":"eA=="}}' \
    "{\"name\":\"$(printf 'a%.0s' $(seq 100))\",\"entry\":{\"version\":\"1.0.0\"}}"; do
    c=$(post "$b")
    case $c in 4??) ;; *) fail "publish with body '$b': $c";; esac
done
for u in /packages/../tokens /packages/..%2ftokens.json /dl/hello/../../tokens /dl/x /tokens /owners/hello /files/hello/1.0.0.json /packages/HELLO.json; do
    c=$(curl -s -o /dev/null -w '%{http_code}' "$base$u")
    [ "$c" = 404 ] || fail "GET $u: $c"
done
head -c 20000 /dev/urandom > "$dir/junk"
curl -s -o /dev/null -H "Authorization: Bearer $alice" --data-binary @"$dir/junk" "$base/api/v1/publish"
c=$(curl -s -o /dev/null -w '%{http_code}' "$base/config.json")
[ "$c" = 200 ] || fail "server after junk: $c"
ls "$data/index/packages" | grep -qv '^hello.json$' && fail "bad requests made files: $(ls "$data/index/packages")"

[ $bad = 0 ] && echo "registry: all passed"
exit $bad
