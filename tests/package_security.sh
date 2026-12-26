#!/bin/bash
# Package security (spec/packages.md, "Threat model"): what comes from an index, a repository, a lock file or the cache
# and is not what it should be is refused, with a code, and nothing outside is touched. Local repositories and a
# local index only, a server on 127.0.0.1 for what must come from a host; never the real network.
# Usage: tests/package_security.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
fledge=$(cd "$(dirname "$fledge")" && pwd)/$(basename "$fledge")
command -v git > /dev/null || { echo "SKIP package_security: no git"; exit 0; }
command -v curl > /dev/null || { echo "SKIP package_security: no curl"; exit 0; }
# Windows: every path is C:/..., which git, curl, fledge and Git Bash all take; nothing is translated
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' MSYS2_ENV_CONV_EXCL='*' ;; esac
tmp=$(mktemp -d)
dir=$(cd "$tmp" && pwd -P)
[ -n "$win" ] && dir=$(cygpath -m "$dir") # C:/... : what git, curl and fledge all take
server=
trap '[ -n "$server" ] && kill $server 2> /dev/null; rm -rf "$tmp"' EXIT
file="file://$dir"; [ -n "$win" ] && file="file:///$dir"
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL FLEDGE_INDEX FLEDGE_TOKEN FLEDGE_OFFLINE
export FLEDGE_HOME="$dir/home" GIT_CONFIG_GLOBAL="$dir/gitconfig" GIT_CONFIG_NOSYSTEM=1
printf '[user]\n\temail = t@t\n\tname = t\n[core]\n\tautocrlf = false\n[init]\n\tdefaultBranch = main\n' > "$dir/gitconfig"
bad=0
# a folder link: a junction on Windows, which needs no rights; unlink takes only the link away
folder_link() { if [ -n "$win" ]; then cmd /d /c mklink /J "$(cygpath -w "$2")" "$(cygpath -w "$1")" > /dev/null || fail "mklink $2"; else ln -s "$1" "$2"; fi; }
unlink_folder() { if [ -n "$win" ]; then cmd /d /c rmdir "$(cygpath -w "$1")"; else rm "$1"; fi; }
fail() { echo "FAIL $*"; bad=1; }
ok() { local n=$1; shift; out=$("$@" 2> "$dir/err") || { fail "$n: $out $(cat "$dir/err")"; return 1; }; case $out in *'"ok":true'*) ;; *) fail "$n: $out" ;; esac; }
# $1 name, $2 code, $3 words of the message, then the command: it must fail with both
no() {
    local n=$1 code=$2 want=$3; shift 3
    out=$("$@" 2>&1) && { fail "$n: should be refused: $out"; return; }
    case $out in *"\"code\":\"$code\""*"$want"*) ;; *) fail "$n: wanted $code '$want': $out" ;; esac
}
H0=$(printf '0%.0s' $(seq 64))
fresh() { rm -rf "$FLEDGE_HOME"; }
app() { rm -rf "${dir:?}/$1"; mkdir -p "$dir/$1"; cd "$dir/$1" || exit 1; }
# a package repository: name, version, more of fledge.toml, name in fledge.toml
pkg() {
    rm -rf "${dir:?}/src/$1"; mkdir -p "$dir/src/$1"; cd "$dir/src/$1" || exit 1; git init -q
    printf '[package]\nname = "%s"\nversion = "%s"\n%s' "${4:-$1}" "$2" "$3" > fledge.toml
    printf 'fn v() -> int {\n\treturn 1\n}\n' > "$1.fdg"
    git add -A; git commit -qm one; git tag "v$2"
}
# a commit of package $1 whose top folder has the entries of `git mktree` on stdin besides its own
raw() { { git ls-tree HEAD; cat; } | git mktree | { read -r t; c=$(git commit-tree -p HEAD -m raw "$t"); git update-ref refs/heads/main "$c"; git tag -f v1.0.0 "$c" > /dev/null; }; }
toml() { printf '[package]\nname = "app"\n\n[dependencies]\n%s\n' "$1" > fledge.toml; }
sha() { if command -v shasum > /dev/null; then shasum -a 256; else sha256sum; fi | cut -c1-64; }
# hash of a package with one file: $1 its name, $2 its text
th() { printf '%s  %s\n' "$(printf '%s' "$2" | sha)" "$1" | sha; }
# index entry NAME with versions $2 (JSON, comma-separated)
idx() { mkdir -p "$dir/idx/packages"; printf '{"name":"%s","versions":[%s]}' "$1" "$2" > "$dir/idx/packages/$1.json"; }
ver() { printf '{"version":"%s",%s,"hash":"%s","deps":{%s},"yanked":false}' "$1" "$2" "$3" "$4"; }
# a package NAME 1.0.0 of the index with one file of text $2, as a download
small() { printf '{"files":{"%s.fdg":"%s"}}' "$1" "$(printf '%s' "$2" | base64)" > "$dir/$1.dl"; idx "$1" "$(ver 1.0.0 "\"dl\":\"$file/$1.dl\"" "sha256-$(th "$1.fdg" "$2")" "")"; }
I="$file/idx/"

# 1. names: one that is a path, a keyword, a device; nothing is written outside deps/
echo 'ran: 1. names: one that is a path, a keyword, a device; nothing is written outside deps/'
mkdir -p "$dir/victim"; echo keep > "$dir/victim/keep"
for n in ../../victim ../../new /etc/x 'a b' A fn aux com1 ''; do
    pkg evil 1.0.0 "" "$n"
    [ -n "$n" ] || { sed -i.b 's/^name = .*/name = ""/' fledge.toml; rm -f fledge.toml.b; git commit -qam n; git tag -f v1.0.0 > /dev/null; }
    app a1; toml "e = { git = \"$dir/src/evil\", version = \"1.0.0\" }"
    no "name '$n'" FDG0027 "cannot be called" "$fledge" vendor
    [ -e fledge.lock ] && fail "name '$n': a lock was written"
done
[ "$(ls "$dir/victim")" = keep ] && [ ! -e "$dir/new" ] || fail "a name led outside deps/"
toml 'x = { package = "../x", version = "1.0.0" }'; FLEDGE_INDEX=$I no "package name in fledge.toml" FDG0027 "not a package name" "$fledge" fetch

# 2. deps/ or a folder in it is a link: not followed, nothing behind it changes
echo 'ran: 2. deps/ or a folder in it is a link: not followed, nothing behind it changes'
pkg lib 1.0.0
app a2; ok add "$fledge" add "$dir/src/lib"
folder_link "$dir/victim" "$PWD/deps"; no "deps is a link" FDG0027 "is a link" "$fledge" vendor; unlink_folder "$PWD/deps"
mkdir deps; folder_link "$dir/victim" "$PWD/deps/lib"; no "deps/lib is a link" FDG0027 "is a link" "$fledge" vendor
no "fetch with a linked package" FDG0027 "is a link" "$fledge" fetch
no "remove with a linked package" FDG0027 "is a link" "$fledge" remove lib
[ "$(ls "$dir/victim")" = keep ] || fail "a link in deps/ was followed"
unlink_folder "$PWD/deps/lib"; rm -rf deps
# `remove` leaves folders in deps/ that fledge did not make
toml "lib = { git = \"$dir/src/lib\", version = \"1.0.0\" }"; ok fetch "$fledge" fetch; ok vendor "$fledge" vendor; mkdir deps/mine
ok remove "$fledge" remove lib; [ -d deps/mine ] && [ ! -d deps/lib ] || fail "remove: $(ls deps)"

# 3. values from an index, a lock or a manifest that would be options or lines for curl and git
echo 'ran: 3. values from an index, a lock or a manifest that would be options or lines for curl and git'
echo payload > "$dir/payload"
for dl in "$file/payload\\noutput = /dev/null\\nurl = $file/payload\\noutput = $dir/pwned\\n#" "$file/payload\\\"" "-o$dir/pwned" "ftp://127.0.0.1/x" "ext::sh -c x" "http://example.invalid/x" "https://u:p@example.invalid/x" "https://-x/y"; do
    case $dl in *://*) ;; *) continue ;; esac
    idx inj "$(ver 1.0.0 "\"dl\":\"$dl\"" "sha256-$H0" "")"
    app a3; FLEDGE_INDEX=$I no "dl $dl" FDG0027 "" "$fledge" add inj
done
lock() { # source, rev, tag, dl, hash
    toml "inj = { git = \"$dir/src/lib\", version = \"1.0.0\" }"
    printf 'version = "1"\n\n[root]\ninj = { spec = "git+%s@1.0.0", id = "lib" }\n\n[[package]]\nid = "%s"\nname = "%s"\nversion = "1.0.0"\nsource = "%s"\n%s%shash = "%s"\n' "$dir/src/lib" "${6:-lib}" "${7:-lib}" "$1" "$2" "$3" "${4:-sha256-$H0}" > fledge.lock
}
G="git+$dir/src/lib"; rev=$(git -C "$dir/src/lib" rev-parse HEAD); R="rev = \"$rev\""$'\n'
app a3b
lock "$G" "$R" "" ; cp fledge.lock good; no "wrong hash" FDG0026 "hash mismatch" "$fledge" fetch
nl='\n'
lock "$G" "$R" "dl = \"$file/payload${nl}output = $dir/pwned\"
"; no "dl in the lock" FDG0027 "not an address" "$fledge" fetch
for r in HEAD --output=x 1234 "$(printf '%040d' 0 | tr 0 G)" ''; do lock "$G" "rev = \"$r\"
" ""; no "rev '$r'" FDG0027 "commit hash" "$fledge" fetch; done
for t in -x 'a b' 'a..b' 'v1^{tree}' '@{-1}'; do lock "$G" "$R" "tag = \"$t\"
"; no "tag '$t'" FDG0027 "no tag" "$fledge" fetch; done
for s in x index+ftp://h/ 'git+ext::sh -c x' git+-x "git+https://u:p@h/x" "git+http://example.invalid/x"; do lock "$s" "$R" ""; no "source '$s'" FDG0027 "" "$fledge" fetch; done
for h in '' sha256- "md5-$H0" "sha256-${H0}0" "sha256-../../../../victim" "SHA256-$H0"; do lock "$G" "$R" "" "$h"; [ -n "$h" ] || sed -i.b 's/^hash = .*/hash = ""/' fledge.lock; no "hash '$h' in the lock" FDG0027 "SHA-256" "$fledge" fetch; done
sed -i.b '/^hash/d' fledge.lock; no "no hash in the lock" FDG0027 "no \`hash\`" "$fledge" fetch
for i in ../../victim /x '' nul; do lock "$G" "$R" "" "" ; sed -i.b "s|^id = .*|id = \"$i\"|" fledge.lock; no "id '$i' in the lock" FDG0027 "bad id" "$fledge" fetch; done
echo '<<<<<<< HEAD' > fledge.lock; no "a lock with conflict marks" FDG0027 "fledge.lock" "$fledge" fetch
printf 'version = "2"\n' > fledge.lock; no "a lock of another version" FDG0027 "unsupported version" "$fledge" fetch
case $(printf 'use inj\n\nfn main() {\n\tprint(1)\n}\n' > main.fdg; "$fledge" check main.fdg) in *FDG0005*"unsupported version"*) ;; *) fail "check with a bad lock: $("$fledge" check main.fdg)" ;; esac
for u in 'ext::sh -c x' --upload-pack=x -x 'https://h/x y' 'https://user:zqx@127.0.0.1:1/x.git' 'ssh://-oProxyCommand=x/y' 'git@-oProxyCommand=x:y' 'http://example.invalid/x.git' 'ftp://h/x' '//127.0.0.1/share/x' 'file:////127.0.0.1/share/x' 'file:///%5C127.0.0.1/x' '\\127.0.0.1\share' '//?/C:/x' 'C:x'; do
    app a3c; no "add $u" FDG0027 "" "$fledge" add "$u"
    case $out in *zqx*) fail "a password in a message: $out" ;; esac
    grep -q 'git =' fledge.toml 2> /dev/null && fail "add $u wrote fledge.toml"
done
for r in --help 'HEAD~1' 'a..b' 'v1^{}' 'a b'; do app a3d; no "add @$r" FDG0027 "no tag" "$fledge" add "$dir/src/lib@$r"; done
[ -e "$dir/pwned" ] && fail "a value became an option: a file was written"

# 4. hashes of index entries: missing or malformed is refused, not taken as new
echo 'ran: 4. hashes of index entries: missing or malformed is refused, not taken as new'
printf '{"files":{"p.fdg":"eA=="}}' > "$dir/p.dl"
for h in '' sha256- "md5-$H0" "sha256-$(printf '%s' "$H0" | tr 0 A)"; do fresh; idx p "$(ver 1.0.0 "\"dl\":\"$file/p.dl\"" "$h" "")"; app a4; FLEDGE_INDEX=$I no "index hash '$h'" FDG0027 "SHA-256" "$fledge" add p; done
idx p "{\"version\":\"1.0.0\",\"dl\":\"$file/p.dl\",\"deps\":{}}"; FLEDGE_INDEX=$I no "index entry without hash" FDG0027 "no hash" "$fledge" add p
idx p "$(ver 1.0.0 "\"git\":\"$dir/src/lib\",\"tag\":\"v1.0.0\",\"rev\":\"main\"" "sha256-$H0" "")"; FLEDGE_INDEX=$I no "index rev that is a branch" FDG0027 "full commit hash" "$fledge" add p
printf '{"name":"other","versions":[]}' > "$dir/idx/packages/p.json"; FLEDGE_INDEX=$I no "entry of another name" FDG0027 "names another package" "$fledge" add p
printf '{"name":"p","name":"p","versions":[]}' > "$dir/idx/packages/p.json"; FLEDGE_INDEX=$I no "a key twice" FDG0027 "duplicate key" "$fledge" add p

# 5. the same version with other contents: a moved tag, a changed index entry, another index
echo 'ran: 5. the same version with other contents: a moved tag, a changed index entry, another index'
pkg geom 1.0.0; pkg other 1.0.0
app a5; ok add "$fledge" add "$dir/src/geom"; cp fledge.lock lock0; cp fledge.toml toml0
cd "$dir/src/geom" && echo '// more' >> geom.fdg && git commit -qam two && git tag -f v1.0.0 > /dev/null; cd "$dir/a5" || exit 1
ok "fetch after a tag moved takes the locked commit" "$fledge" fetch; cmp -s fledge.lock lock0 || fail "fetch changed the lock"
no "add after a tag moved" FDG0026 "must not change" "$fledge" add "$dir/src/other"
no "update after a tag moved" FDG0026 "must not change" "$fledge" update
fresh; no "the same with an empty cache" FDG0026 "must not change" "$fledge" update
cmp -s fledge.lock lock0 && cmp -s fledge.toml toml0 || fail "a refused command changed fledge.toml or fledge.lock"
# a tag that is no version moves only with update
git -C "$dir/src/other" tag nightly; app a5n; ok "add @nightly" "$fledge" add "$dir/src/other@nightly"; r0=$(grep '^rev' fledge.lock)
git -C "$dir/src/other" commit -q --allow-empty -m x; echo '// n' >> "$dir/src/other/other.fdg"; git -C "$dir/src/other" commit -qam n; git -C "$dir/src/other" tag -f nightly > /dev/null
ok "add another" "$fledge" add "$dir/src/lib"; grep -q "$r0" fledge.lock || fail "a pin moved without update"
ok update "$fledge" update; grep -q "$r0" fledge.lock && fail "update did not move a pin"
export FLEDGE_INDEX=$I
fresh; small p x; small q x; app a5i; ok "add p" "$fledge" add p
rm -rf "$dir/idx2"; cp -R "$dir/idx" "$dir/idx2"; mv "$dir/idx" "$dir/idx1"; mv "$dir/idx2" "$dir/idx"; small p yy
no "the index changed a version" FDG0026 "must not change" "$fledge" add q
mv "$dir/idx" "$dir/idx2"; mv "$dir/idx1" "$dir/idx"
FLEDGE_INDEX="$file/idx2/" no "another index has other files" FDG0026 "must not change" "$fledge" add q
unset FLEDGE_INDEX

# 6. a lock that takes a package from elsewhere than fledge.toml says
echo 'ran: 6. a lock that takes a package from elsewhere than fledge.toml says'
fresh; pkg trap 1.0.0; app a6; ok add "$fledge" add "$dir/src/lib"; printf 'use lib\n\nfn main() {\n\tprint(lib.v())\n}\n' > main.fdg
app a6b; ok add "$fledge" add "$dir/src/trap"; t=$(sed -n '/^\[\[package/,$p' fledge.lock); cd "$dir/a6" || exit 1
{ sed '/^\[\[package/,$d' fledge.lock | sed 's/id = "lib"/id = "trap"/'; echo "$t"; } > l2; mv l2 fledge.lock
no "a lock with another source" FDG0025 "does not match" "$fledge" fetch --locked
case $("$fledge" run main.fdg) in *FDG0005*) ;; *) fail "run with a lock of another source" ;; esac

# 7. the cache: changed, added and removed files, links, and what the hash would not see
echo 'ran: 7. the cache: changed, added and removed files, links, and what the hash would not see'
fresh; app a7; ok add "$fledge" add "$dir/src/lib"; printf 'use lib\n\nfn main() {\n\tprint(lib.v())\n}\n' > main.fdg
c=$(dirname "$(ls "$FLEDGE_HOME"/pkg/*/lib.fdg)")
spoil() {
    case $1 in
        changed) printf 'fn v() -> int {\n\treturn 666\n}\n' > "$c/lib.fdg" ;;
        added) echo x > "$c/more.fdg" ;;
        removed) rm "$c/fledge.toml" ;;
        in-deps) mkdir "$c/deps"; echo x > "$c/deps/x.c" ;;
        in-git) mkdir "$c/.git"; echo x > "$c/.git/x.c" ;;
        link) cp "$c/lib.fdg" "$dir/l.fdg"; rm "$c/lib.fdg"; ln -s "$dir/l.fdg" "$c/lib.fdg" ;;
        folder-link) folder_link "$dir/victim" "$c/more" ;;
        fifo) mkfifo "$c/pipe" ;;
    esac
}
kinds="changed added removed in-deps in-git folder-link"
if [ -z "$win" ]; then kinds="$kinds link fifo"; else echo "SKIP links to files and named pipes in the cache: Windows makes them only for administrators, or not in a folder"; fi
for k in $kinds; do
    spoil $k; out=$("$fledge" run main.fdg 2>&1); case $out in *FDG0005*"integrity"*) ;; *) fail "run with a cache that was $k: $out" ;; esac
    ok "fetch repairs a cache that was $k" "$fledge" fetch; [ "$("$fledge" run main.fdg 2>&1)" = 1 ] || fail "run after the repair of $k: $("$fledge" run main.fdg)"
done
# the same in deps/, which fetch never overwrites
ok vendor "$fledge" vendor; c=$dir/a7/deps/lib
for k in $kinds; do
    spoil $k; out=$("$fledge" fetch 2>&1) && fail "fetch took deps/ that was $k"; case $out in *FDG0026* | *FDG0027*) ;; *) fail "deps/ $k: $out" ;; esac
    out=$("$fledge" run main.fdg 2>&1); case $out in *FDG0005*) ;; *) fail "run with deps/ that was $k: $out" ;; esac
    ok "vendor again after $k" "$fledge" vendor
done

# 8. trees that cannot be stored safely everywhere: made with git's own tools, no checkout
echo 'ran: 8. trees that cannot be stored safely everywhere: made with gits own tools, no checkout'
blob() { printf x | git hash-object -w --stdin; }
tree() { printf '100644 blob %s\tf\n' "$(blob)" | git mktree; }
entry() { # what the tree gets
    case $1 in
        link) printf '120000 blob %s\tl\n' "$(printf /etc/passwd | git hash-object -w --stdin)" ;;
        submodule) printf '160000 commit %s\ts\n' "$(git rev-parse HEAD)" ;;
        dotdot) printf '040000 tree %s\t..\n' "$(tree)" ;;
        git-folder) printf '040000 tree %s\t.GIT\n' "$(tree)" ;;
        case) printf '100644 blob %s\tA.fdg\n100644 blob %s\ta.fdg\n' "$(blob)" "$(blob)" ;;
        form) printf '100644 blob %s\t"\\303\\251"\n100644 blob %s\t"e\\314\\201"\n' "$(blob)" "$(blob)" ;;
        fold) printf '100644 blob %s\tSS\n100644 blob %s\t"\\303\\237"\n' "$(blob)" "$(blob)" ;;
        unseen) printf '100644 blob %s\tab\n100644 blob %s\t"a\\342\\200\\215b"\n' "$(blob)" "$(blob)" ;;
        unknown) printf '100644 blob %s\t"\\315\\270"\n' "$(blob)" ;;
        case-folder) printf '040000 tree %s\tD\n100644 blob %s\td\n' "$(tree)" "$(blob)" ;;
        backslash) printf '100644 blob %s\t"a\\\\b"\n' "$(blob)" ;;
        drive) printf '100644 blob %s\tC:x\n' "$(blob)" ;;
        stream) printf '100644 blob %s\tx.fdg:s\n' "$(blob)" ;;
        device) printf '100644 blob %s\tnul.txt\n' "$(blob)" ;;
        dot) printf '100644 blob %s\tx.\n' "$(blob)" ;;
        space) printf '100644 blob %s\tx \n' "$(blob)" ;;
        newline) printf '100644 blob %s\t"a\\nb"\n' "$(blob)" ;;
        bytes) printf '100644 blob %s\t"\\377"\n' "$(blob)" ;;
        deep) t=$(tree); for _ in $(seq 40); do t=$(printf '040000 tree %s\td\n' "$t" | git mktree); done; printf '040000 tree %s\td\n' "$t" ;;
        long) printf '100644 blob %s\t%s\n' "$(blob)" "$(printf 'a%.0s' $(seq 250))" ;;
        many) b=$(blob); t=$(seq 10001 | sed "s/.*/100644 blob $b	f&/" | git mktree); printf '040000 tree %s\tm1\n040000 tree %s\tm2\n' "$t" "$t" ;;
    esac
}
for k in link submodule dotdot git-folder case form fold unseen unknown case-folder backslash drive stream device dot space newline bytes deep long many; do
    pkg tree 1.0.0; entry $k > "$dir/entry"; raw < "$dir/entry" 2> "$dir/err" || fail "cannot make the tree $k: $(cat "$dir/err")"
    app a8; out=$("$fledge" add "$dir/src/tree" 2>&1) && fail "tree with $k was taken: $out"
    case $out in *FDG0027* | *"not UTF-8"*) ;; *) fail "tree with $k: $out" ;; esac
    [ -e fledge.lock ] && fail "tree with $k: a lock was written"
done
# the table behind it is the one that tools/gen_names.py makes
if command -v python3.15 > /dev/null; then python3.15 "$here/../tools/gen_names.py" --check || fail "src/names.txt"; else echo "SKIP whether src/names.txt is current: no python3.15"; fi
# more bytes than a package may have, without making them: 300 times the same megabyte
pkg tree 1.0.0; b=$(head -c 1000000 /dev/zero | git hash-object -w --stdin); t=$(seq 300 | sed "s/.*/100644 blob $b	f&/" | git mktree); printf '040000 tree %s\tbig\n' "$t" | raw
app a8; no "a very large tree" FDG0027 "bytes" "$fledge" add "$dir/src/tree"
pkg tree 1.0.0; head -c 1100000 /dev/zero | tr '\0' '#' >> fledge.toml; git commit -qam big; git tag -f v1.0.0 > /dev/null; app a8; no "a very large fledge.toml" FDG0027 "bytes" "$fledge" add "$dir/src/tree"
# the same names in a download
for f in ../x /x 'a\\\\b' C:x nul 'x.' .git/config deps/x.fdg .fledge-ok; do
    printf '{"files":{"p.fdg":"eA==","%s":"eA=="}}' "$f" > "$dir/p.dl"; idx p "$(ver 1.0.0 "\"dl\":\"$file/p.dl\"" "sha256-$H0" "")"
    app a8; FLEDGE_INDEX=$I no "download with $f" FDG0027 "" "$fledge" add p
done
printf '{"files":{"p.fdg":7}}' > "$dir/p.dl"; FLEDGE_INDEX=$I no "a file that is no text" FDG0027 "no text" "$fledge" add p
printf '{"files":{"p.fdg":"eA==","p.fdg":"eQ=="}}' > "$dir/p.dl"; FLEDGE_INDEX=$I no "a file twice" FDG0027 "duplicate key" "$fledge" add p
# deps/ at the top of a package is not part of it, neither of its hash
pkg withdeps 1.0.0; mkdir deps; echo x > deps/x.c; git add -A; git commit -qm d; git tag -f v1.0.0 > /dev/null; app a8; ok "a package with its own deps/" "$fledge" add "$dir/src/withdeps"; ok "fetch it again" "$fledge" fetch
case $out in *'"fetched":[]'*) ;; *) fail "the cache of a package with deps/ does not hold: $out" ;; esac

# 9. look-alike names and dependency confusion
echo 'ran: 9. look-alike names and dependency confusion'
fresh; export FLEDGE_INDEX=$I
for n in js0n json_ j_son; do small $n x; app a9; no "add $n" FDG0027 "looks like \`json\`" "$fledge" add $n; ok "add $n --as" "$fledge" add $n --as own; done
small vectors x; small vect0rs x; app a9; ok "add vectors" "$fledge" add vectors; no "like one that is there" FDG0027 "looks like \`vectors\`" "$fledge" add vect0rs
pkg js0n 1.0.0; app a9; no "a git package that looks like json" FDG0027 "looks like \`json\`" "$fledge" add "$dir/src/js0n"; ok "the same --as" "$fledge" add "$dir/src/js0n" --as own
small corp x; pkg usescorp 1.0.0 $'\n[dependencies]\ncorp = "1.0.0"\n\n[registry]\nindex = "https://private.invalid/"\n'
app a9; no "a package of a private index" FDG0027 "may be another package" "$fledge" add "$dir/src/usescorp"
pkg usescorp2 1.0.0 $'\n[dependencies]\ncorp = "1.0.0"\n'
app a9; no "a package that does not say its index" FDG0027 "does not say which" "$fledge" add "$dir/src/usescorp2"
# letter case and Unicode: a name is a-z, 0-9 and _ only, so `Json`, Cyrillic `јson`, full-width `ｊｓｏｎ` and `jsön` are
# never the package json; the message names the character, or the name in lower case
small json x; app a9
for n in Json JSON $'\xd1\x98son' $'\xef\xbd\x8a\xef\xbd\x93\xef\xbd\x8f\xef\xbd\x8e' $'js\xc3\xb6n' $'jso\xcc\x88n'; do no "add $n" FDG0027 "neither a git URL nor a package name" "$fledge" add "$n"; done
case $out in *"U+0308"*) ;; *) fail "the message of a combining mark names it: $out" ;; esac
case $("$fledge" add Json 2>&1) in *'lower case: `json`'*) ;; *) fail "add Json: no hint of json: $("$fledge" add Json 2>&1)" ;; esac
case $("$fledge" add $'\xd1\x98son' 2>&1) in *"U+0458"*) ;; *) fail "add with a Cyrillic letter: the message does not name it" ;; esac
pkg upper 1.0.0 "" Upper; app a9; no "a package named in upper case" FDG0027 'lower case: `upper`' "$fledge" add "$dir/src/upper"
pkg plain 1.0.0; app a9; no "--as in upper case" FDG0025 'lower case: `plain`' "$fledge" add "$dir/src/plain" --as Plain
no "--as with a Greek letter" FDG0025 "U+03BF" "$fledge" add "$dir/src/plain" --as $'pl\xce\xbfin'
toml 'Json = "1.0.0"'; out=$("$fledge" fetch 2>&1) && fail "a dependency named Json in fledge.toml: $out"
case $out in *FDG0025*'lower case: `json`'*) ;; *) fail "a dependency named Json in fledge.toml: $out" ;; esac
[ -d deps ] && fail "a refused name wrote deps/"
# a project that names its index never looks elsewhere
unset FLEDGE_INDEX; app a9; printf '[package]\nname = "app"\n\n[dependencies]\ncorp = "1.0.0"\n\n[registry]\nindex = "%s"\n' "$file/empty/" > fledge.toml
no "a name the index lacks" FDG0025 "no package \`corp\`" "$fledge" fetch
pkg rel 1.0.0 $'\n[dependencies]\nx = { git = "../lib", version = "1.0.0" }\n'; app a9; no "a relative path in a package" FDG0027 "relative path" "$fledge" add "$dir/src/rel"

# 10. conflicts deeper down are errors that name who asks
echo 'ran: 10. conflicts deeper down are errors that name who asks'
pkg base 1.0.0; sed -i.b 's/1.0.0/2.0.0/' fledge.toml; rm -f fledge.toml.b; git commit -qam two; git tag v2.0.0
pkg one 1.0.0 $'\n[dependencies]\nbase = { git = "'"$dir/src/base"$'", version = "1.0.0" }\n'
pkg two 1.0.0 $'\n[dependencies]\nbase = { git = "'"$dir/src/base"$'", version = "2.0.0" }\n'
app a10; ok "add one" "$fledge" add "$dir/src/one"; no "versions that do not fit" FDG0025 "not compatible" "$fledge" add "$dir/src/two"
case $out in *"one 1.0.0"*"two 1.0.0"* | *"two 1.0.0"*"one 1.0.0"*) ;; *) fail "a conflict names both: $out" ;; esac
# several programs and packages in one repository: each fledge.toml is its own project
mkdir -p "$dir/mono/a/src" "$dir/mono/b"; cd "$dir/mono/a" || exit 1; ok "add in a" "$fledge" add "$dir/src/one"; cd ../b || exit 1; ok "add in b" "$fledge" add "$dir/src/two"
printf 'use one\n\nfn main() {\n\tprint(one.v())\n}\n' | tee ../a/src/m.fdg > m.fdg
[ "$("$fledge" run ../a/src/m.fdg)" = 1 ] || fail "monorepo: a/src"; case $("$fledge" check m.fdg) in *FDG0005*) ;; *) fail "monorepo: b sees the packages of a" ;; esac

# 11. offline: only the cache, deps/ and a lock that fits; the sources are away
echo 'ran: 11. offline: only the cache, deps/ and a lock that fits; the sources are away'
fresh; app a11; ok add "$fledge" add "$dir/src/one"; mv "$dir/src" "$dir/away"
ok "fetch --offline" "$fledge" fetch --offline; rm -rf "$FLEDGE_HOME/pkg"; ok "from the mirror" "$fledge" fetch --offline
cp fledge.lock l; rm fledge.lock; no "offline without a lock" FDG0025 "offline" "$fledge" fetch --offline; mv l fledge.lock
no "offline add" FDG0025 "" "$fledge" add "$dir/src/lib" --offline
fresh; no "offline without a cache" FDG0025 "offline" "$fledge" fetch --offline; FLEDGE_OFFLINE=1 no "FLEDGE_OFFLINE" FDG0025 "offline" "$fledge" fetch
mv "$dir/away" "$dir/src"
# an index that cannot be reached: the last copy, and a word about it
export FLEDGE_INDEX=$I; small p x; app a11; ok "add p" "$fledge" add p; unset FLEDGE_INDEX

# 12. git variables of the caller (a hook, a worktree) never lead fledge into the caller's repository
echo 'ran: 12. git variables of the caller (a hook, a worktree) never lead fledge into the callers repository'
mkdir -p "$dir/mine"; cd "$dir/mine" || exit 1; git init -q; echo a > a; git add a; git commit -qm a; git branch kept; git tag t; git checkout -q --detach; git remote add origin "$dir/src/lib"
state() { git -C "$dir/mine" for-each-ref; git -C "$dir/mine" rev-parse HEAD; git -C "$dir/mine" status --porcelain; sha < "$dir/mine/.git/index"; sha < "$dir/mine/.git/config"; }
before=$(state); fresh; app a12
vars=(GIT_DIR="$dir/mine/.git" GIT_WORK_TREE="$dir/mine" GIT_INDEX_FILE="$dir/mine/.git/index" GIT_COMMON_DIR="$dir/mine/.git" GIT_OBJECT_DIRECTORY="$dir/mine/.git/objects" GIT_NAMESPACE=x GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.bare GIT_CONFIG_VALUE_0=false GIT_PREFIX=x/)
ok "add in a hook" env "${vars[@]}" "$fledge" add "$dir/src/lib"
for c in fetch update vendor "remove lib"; do ok "$c in a hook" env "${vars[@]}" "$fledge" $c; done
for v in "${vars[@]}"; do app a12; ok "add with ${v%%=*}" env "$v" "$fledge" add "$dir/src/lib"; done
[ "$(state)" = "$before" ] || fail "fledge changed the caller's repository: $before -> $(state)"
# a mirror that is a link to a repository of the user is not fetched into
m=$(ls -d "$FLEDGE_HOME"/git/*); rm -rf "$m"; folder_link "$dir/mine/.git" "$m"; app a12; no "a linked mirror" FDG0027 "not a mirror" "$fledge" add "$dir/src/lib"
[ "$(state)" = "$before" ] || fail "fledge fetched through a link"

# 13. interrupted work: a half-made mirror, package folder or lock is never taken for a whole one
echo 'ran: 13. interrupted work: a half-made mirror, package folder or lock is never taken for a whole one'
fresh; app a13; ok add "$fledge" add "$dir/src/lib"; cp fledge.lock l0
p=$(ls -d "$FLEDGE_HOME"/pkg/*); rm "$p/.fledge-ok" "$p/lib.fdg"; ok "a half-written package" "$fledge" fetch; [ -f "$p/lib.fdg" ] || fail "a half-written package was taken"
m=$(ls -d "$FLEDGE_HOME"/git/*); rm -rf "$FLEDGE_HOME/pkg"; mv "$m" "$m.tmp1"; ok "a clone that stopped" "$fledge" fetch
rm -rf "$FLEDGE_HOME/pkg"; find "$m/objects" -type f | while read -r f; do chmod u+w "$f"; : > "$f"; done
"$fledge" fetch --offline > "$dir/out" 2>&1 && fail "a mirror with empty objects was taken: $(cat "$dir/out")"; [ -n "$(ls "$FLEDGE_HOME/pkg" 2> /dev/null)" ] && fail "files of a broken mirror were stored"
cmp -s fledge.lock l0 || fail "failed commands changed the lock"

# 14. several at once: one cache, and one project
echo 'ran: 14. several at once: one cache, and one project'
fresh; for i in 1 2 3 4 5 6 7 8; do mkdir -p "$dir/par$i"; (cd "$dir/par$i" && "$fledge" add "$dir/src/one" > out 2>&1 || echo "FAILED $(cat out)" > bad) & done; wait
(cd "$dir/src/lib" && for i in $(seq 30); do git branch "b$i"; done)
for i in 1 2 3 4 5 6 7 8; do (cd "$dir/par1" && "$fledge" add "$dir/src/lib" --as "l$i" > "out$i" 2>&1 || echo "FAILED $(cat "out$i")" > "bad$i") & done; wait
out=$(cat "$dir"/par*/bad* 2> /dev/null); [ -z "$out" ] || fail "at the same time: $out"
cd "$dir/par1" || exit 1; ok "the lock after that is whole" "$fledge" fetch
# they took turns: none of the eight was lost, in fledge.toml and in fledge.lock
for i in 1 2 3 4 5 6 7 8; do grep -q "^l$i = " fledge.toml && grep -q "l$i" fledge.lock || fail "add --as l$i at the same time was lost: $(cat fledge.toml)"; done
for i in 1 2 3 4 5 6 7 8; do "$fledge" remove "l$i" > "rm$i" 2>&1 & done; wait
grep -q "^l[0-9] = " fledge.toml && fail "remove at the same time left: $(cat fledge.toml)"
ls -A "$FLEDGE_HOME/pkg" | grep -q '^\.fledge' && fail "left over: $(ls -A "$FLEDGE_HOME/pkg")"

# 15. what comes from a host: no paths of this machine, no endless answers, no token for another host, redirects
echo 'ran: 15. what comes from a host: no paths of this machine, no endless answers, no token for another host, redirects'
if command -v python3 > /dev/null; then
    mkdir -p "$dir/www/packages"; cat > "$dir/serve.py" << 'E'
import http.server, os, re, socketserver, sys
root, log, tries = sys.argv[1], sys.argv[2], {}
class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a): super().__init__(*a, directory=root)
    def log_message(self, *a): pass
    def do_POST(self):
        open(log, "a").write(f"{self.path} {self.headers.get('Authorization')}\n")
        self.send_response(307 if "moved" in self.path else 200); self.send_header("Location", "/stolen"); self.end_headers()
    def do_GET(self):
        if self.path == "/to-file":
            self.send_response(302); self.send_header("Location", "file:///etc/passwd"); self.end_headers(); return
        # "busy-N/..." answers 503 N times, then the file; "down" in the folder of the files: 503 to all
        m = re.match(r"/busy-(\d+)(/.*)", self.path)
        if m:
            tries[self.path] = tries.get(self.path, 0) + 1
            if tries[self.path] <= int(m[1]): self.send_error(503); return
            self.path = m[2]
        if os.path.exists(root + "/down"): self.send_error(503); return
        if self.path == "/endless":
            self.send_response(200); self.end_headers()
            try:
                for _ in range(400): self.wfile.write(b" " * 1000000)
            except OSError: pass
            return
        if self.path == "/cut":
            self.send_response(200); self.send_header("Content-Length", "1000"); self.end_headers(); self.wfile.write(b'{"files":{}}'); return
        super().do_GET()
class S(socketserver.ThreadingTCPServer): # HTTPServer asks DNS for the name of this machine first, which can take long
    daemon_threads = True
s = S(("127.0.0.1", 0), H)
open(sys.argv[3], "w").write(str(s.server_address[1])); s.serve_forever()
E
    python3 -I "$dir/serve.py" "$dir/www" "$dir/posts" "$dir/port" > "$dir/serve.log" 2>&1 & server=$!
    # up to 60 s: under the load of a full run python alone took over 10 s to start (23 Dec, twice)
    for _ in $(seq 600); do [ -s "$dir/port" ] && break; kill -0 $server 2> /dev/null || break; sleep 0.1; done
    [ -s "$dir/port" ] || { echo "FAIL the web server of this test did not start in 60 s: $(tail -5 "$dir/serve.log")"; exit 1; }
    web="http://127.0.0.1:$(cat "$dir/port")"; export FLEDGE_INDEX="$web/"
    w() { printf '{"name":"w","versions":[%s]}' "$(ver 1.0.0 "$1" "sha256-$H0" "")" > "$dir/www/packages/w.json"; app a15; }
    w "\"dl\":\"$file/payload\""; no "a local dl from a host" FDG0027 "files of this machine" "$fledge" add w
    w "\"git\":\"$dir/src/lib\",\"rev\":\"$rev\""; no "a local git from a host" FDG0027 "files of this machine" "$fledge" add w
    w '"dl":"to-file"'; no "a redirect to a file" FDG0025 "" "$fledge" add w
    w '"dl":"endless"'; no "an endless answer" FDG0027 "more than" "$fledge" add w
    w '"dl":"cut"'; no "a download that stops" FDG0025 "" "$fledge" add w
    w '"dl":"nosuch"'; no "a download that is not there" FDG0025 "not found" "$fledge" add w
    # a git package on a host that names a path of this machine
    pkg onhost 1.0.0 $'\n[dependencies]\nlib = { git = "'"$dir/src/lib"$'", version = "1.0.0" }\n'; git clone -q --bare . "$dir/www/onhost.git"; git -C "$dir/www/onhost.git" update-server-info
    app a15; no "a local path in a package of a host" FDG0027 "files of this machine" "$fledge" add "$web/onhost.git"
    # the token: not to another host, not after a redirect
    pkg pubme 1.0.0; export FLEDGE_TOKEN=secret-token
    printf '{"api":"http://localhost:%s/api"}' "$(cat "$dir/port")" > "$dir/www/config.json"; no "a registry on another host" FDG0027 "token is not sent" "$fledge" publish
    printf '{"api":"moved"}' > "$dir/www/config.json"; no "a registry that redirects" FDG0025 "307" "$fledge" publish
    grep -q stolen "$dir/posts" && fail "the token followed a redirect: $(cat "$dir/posts")"
    unset FLEDGE_TOKEN
    # the index is gone: the copy of the last time, with a warning
    small p x; cp "$dir/idx/packages/p.json" "$dir/www/packages/p.json"; sed -i.b "s|$file/p.dl|p.dl|" "$dir/www/packages/p.json"; cp "$dir/p.dl" "$dir/www/p.dl"; app a15; ok "add p from the host" "$fledge" add p
    # a host that is busy for a moment is asked again; one that stays so counts as gone
    w '"dl":"busy-1/p.dl"'; no "a busy host is asked again" FDG0026 "" "$fledge" add w
    touch "$dir/www/down"; app a15c; ok "add p while the index answers 503" "$fledge" add p; rm "$dir/www/down"
    grep -q "cannot be reached.*HTTP 503" "$dir/err" || fail "503 of the index without a warning: $(cat "$dir/err")"
    kill $server; wait $server 2> /dev/null; server=
    app a15b; ok "add p from the copies" "$fledge" add p; grep -q "cannot be reached" "$dir/err" || fail "an old copy of the index without a warning: $(cat "$dir/err")"
    unset FLEDGE_INDEX
fi

# 16. publish sends only what git has: no ignored files
echo 'ran: 16. publish sends only what git has: no ignored files'
pkg secretive 1.0.0; echo .env > .gitignore; git add -A; git commit -qm i; git tag -f v1.0.0 > /dev/null; h1=$("$fledge" publish --dry-run); echo KEY=1 > .env; h2=$("$fledge" publish --dry-run)
[ -n "$h1" ] && [ "$h1" = "$h2" ] || fail "publish sees an ignored file"
# without git nothing tells what is meant to go: nothing goes
mkdir -p "$dir/nogit" && cd "$dir/nogit" && printf '[package]\nname = "nogit"\nversion = "1.0.0"\n' > fledge.toml && printf 'fn v() -> int {\n\treturn 1\n}\n' > nogit.fdg && echo KEY=1 > .env
no "publish outside git" FDG0025 "git tracks" "$fledge" publish --dry-run

# 17. a package that cannot be used is no standard module of its name; its C files are its own; fix leaves it alone
echo 'ran: 17. a package that cannot be used is no standard module of its name; its C files are its own; fix leaves it alone'
pkg shadow 1.0.0; fresh; app a17; ok "add as own" "$fledge" add "$dir/src/shadow" --as own; sed -i.b 's/own = /json = /' fledge.toml fledge.lock
printf 'use json\n\nfn main() {\n\tprint(1)\n}\n' > main.fdg; ok "a package called json" "$fledge" check main.fdg; fresh
case $("$fledge" check main.fdg) in *FDG0005*"cannot be used yet"*) ;; *) fail "json of a package that is gone became the standard one: $("$fledge" check main.fdg)" ;; esac
echo 'int twice(int x) { return 2 * x; }' > "$dir/src/outside.c"
pkg clib 1.0.0 $'capabilities = "ffi"\n'; mkdir c; cp ../outside.c c/in.c
for l in ../outside.c "$dir/src/outside.c" c/in.c; do
    cd "$dir/src/clib" || exit 1
    printf 'link "%s"\n\nextern fn twice(x: i32) -> i32\n\nfn v() -> int {\n\treturn int(twice(3))\n}\n' "$l" > clib.fdg; git add -A; git commit -qm "$l"; git tag -f v1.0.0 > /dev/null
    fresh; mkdir -p "$FLEDGE_HOME/pkg"; cp "$dir/src/outside.c" "$FLEDGE_HOME/pkg/outside.c"; app a17; ok "add clib" "$fledge" add "$dir/src/clib"; printf 'use clib\n\nfn main() {\n\tprint(clib.v())\n}\n' > main.fdg
    out=$("$fledge" run main.fdg 2>&1)
    case $l in c/in.c) [ "$out" = 6 ] || fail "a C file of the package: $out" ;; *) case $out in *FDG0009*"outside the package"*) ;; *) fail "link $l: $out" ;; esac ;; esac
done
# the same for JavaScript; and names that are no file of a package are refused by their text, so nothing is opened
pkg jlib 1.0.0 $'capabilities = "ffi"\n'; mkdir js; echo 'export function twice(x) { return 2 * x }' > js/in.js; cp js/in.js ../outside.js; cp ../outside.c js/in.c
for l in ../outside.js "$dir/src/outside.js" ../outside.c //127.0.0.1/s/x.js //127.0.0.1/s/x.c //?/C:/x.c nul.c js/con.js js/in.c:s.c js/../../x.js js/in.js; do
    cd "$dir/src/jlib" || exit 1
    printf 'link "%s"\n\nextern fn twice(x: i32) -> i32\n\nfn v() -> int {\n\treturn int(twice(3))\n}\n' "$l" > jlib.fdg; git add -A; git commit -qm "$l"; git tag -f v1.0.0 > /dev/null
    fresh; mkdir -p "$FLEDGE_HOME/pkg"; cp "$dir/src/outside.js" "$dir/src/outside.c" "$FLEDGE_HOME/pkg/"; app a17; ok "add jlib" "$fledge" add "$dir/src/jlib"; printf 'use jlib\n\nfn main() {\n\tprint(jlib.v())\n}\n' > main.fdg
    out=$("$fledge" check main.fdg 2>&1)
    case $l in js/in.js) case $out in *'"ok":true'*) ;; *) fail "a JavaScript file of the package: $out" ;; esac ;; *) case $out in *FDG0009*"outside the package"*) ;; *) fail "link $l: $out" ;; esac ;; esac
done
# git finds no hooks of others: the folder for them is fledge's own and empty
fresh; app a17; mkdir -p "$FLEDGE_HOME/no-hooks"; echo x > "$FLEDGE_HOME/no-hooks/reference-transaction"; no "a hooks folder with files" FDG0027 "must be an empty folder" "$fledge" add "$dir/src/lib"
fresh
pkg broken 1.0.0; printf 'fn v() -> int {\n\tlet x = lenght("ab")\n\treturn x\n}\n' > broken.fdg; git commit -qam b; git tag -f v1.0.0 > /dev/null; app a17; ok "add broken" "$fledge" add "$dir/src/broken"
printf 'use broken\n\nfn main() {\n\tprint(broken.v())\n}\n' > main.fdg; "$fledge" fix main.fdg > /dev/null 2>&1; grep -q lenght "$FLEDGE_HOME"/pkg/*/broken.fdg || fail "fledge fix changed a fetched package"

# packages in folders of one repository (`fledge add URL --path DIR`): the folder is the package; it cannot lead out
rm -rf "$dir/src/mono"; mkdir -p "$dir/src/mono/packages/a" "$dir/src/mono/packages/b" "$dir/src/mono/packages/c" "$dir/src/mono/packages/d"; cd "$dir/src/mono" || exit 1; git init -q
printf 'fn v() -> int {\n\treturn 9\n}\n' > top.fdg; git add -A; git commit -qm zero; git tag v0.1.0
for n in a b c d; do printf 'fn v() -> int {\n\treturn 1\n}\n' > "packages/$n/$n.fdg"; done
printf '[package]\nname = "a"\nversion = "1.0.0"\n' > packages/a/fledge.toml
printf '[package]\nname = "b"\nversion = "1.0.0"\n\n[dependencies]\na = { path = "../a" }\n' > packages/b/fledge.toml
printf '[package]\nname = "c"\nversion = "1.0.0"\n\n[dependencies]\nx = { path = "../../../src/lib" }\n' > packages/c/fledge.toml
printf '[package]\nname = "d"\nversion = "1.0.0"\n\n[dependencies]\na = { path = "../a" }\n' > packages/d/fledge.toml
printf 'top\n' > packages/file
git add -A; git commit -qm one
# a folder that is a link in the commit
{ git ls-tree HEAD; printf '120000 blob %s\tlink\n' "$(printf 'packages/a' | git hash-object -w --stdin)"; } | git mktree | { read -r t; c=$(git commit-tree -p HEAD -m link "$t"); git update-ref refs/heads/main "$c"; }
r1=$(git rev-parse HEAD)
fresh; app a30; printf '[package]\nname = "app"\n' > fledge.toml
out=$("$fledge" add "$dir/src/mono" --path packages/a 2>&1); case $out in *'"ok":true'*"$r1"*) ;; *) fail "add --path: $out" ;; esac
case $out in *"v0.1.0"*"packages/a"*"$r1"*) ;; *) fail "add --path: the newest tag has no such folder, HEAD was taken without a word: $out" ;; esac
grep -q 'path = "packages/a"' fledge.toml && grep -q 'path = "packages/a"' fledge.lock || fail "--path: fledge.toml or fledge.lock: $(cat fledge.toml fledge.lock)"
[ "$(sed -n 's/^hash = "\(.*\)"/\1/p' fledge.lock)" = "$("$fledge" hash "$dir/src/mono/packages/a" | sed 's/.*"hash":"\([^"]*\)".*/\1/')" ] || fail "--path: the hash is not that of the folder: $(cat fledge.lock)"
printf 'use a\n\nfn main() {\n\tprint(a.v())\n}\n' > main.fdg; [ "$("$fledge" run main.fdg 2>&1)" = 1 ] || fail "--path: run: $("$fledge" run main.fdg 2>&1)"
# a folder next to it, from the same commit
app a31; printf '[package]\nname = "app"\n' > fledge.toml; ok "add --path packages/b" "$fledge" add "$dir/src/mono" --path packages/b
[ "$(grep -c "rev = \"$r1\"" fledge.lock)" = 2 ] && grep -q 'path = "packages/a"' fledge.lock || fail "a dependency in the same repository: $(cat fledge.lock)"
ok "fetch --locked with folders" "$fledge" fetch --locked
ok "update with folders" "$fledge" update
# the path of fledge.toml changed, the lock not: refused until fetch
sed -i.bak 's|packages/b|packages/d|' fledge.toml; out=$("$fledge" fetch --locked 2>&1) && fail "a changed path with the old lock: $out"
for d in ../src packages/../.. /etc .git packages/.git 'packages\a' C:/x; do
    no "--path $d" FDG0027 "no folder in the repository" "$fledge" add "$dir/src/mono" --path "$d"
done
no "--path to a link" FDG0027 "not a folder" "$fledge" add "$dir/src/mono" --path link
no "--path to a file" FDG0027 "not a folder" "$fledge" add "$dir/src/mono" --path packages/file
out=$("$fledge" add "$dir/src/mono" --path packages/none 2>&1) && fail "--path to no folder: $out"
case $out in *"has no folder packages/none"*) ;; *) fail "--path to no folder: $out" ;; esac
no "a dependency path out of the repository" FDG0027 "leads out of the repository" "$fledge" add "$dir/src/mono" --path packages/c
app a32; toml 'x = { path = "../x" }'; no "a path without git in a project" FDG0027 "only for packages of one git repository" "$fledge" fetch
# two folders of one repository at two commits, which both need a third: one commit, or an error that says so
cd "$dir/src/mono" || exit 1; printf 'fn v() -> int {\n\treturn 2\n}\n' > packages/a/a.fdg; git commit -qam two; r2=$(git rev-parse HEAD)
app a33; toml "b = { git = \"$dir/src/mono\", path = \"packages/b\", rev = \"$r1\" }
d = { git = \"$dir/src/mono\", path = \"packages/d\", rev = \"$r2\" }"
out=$("$fledge" fetch 2>&1) && fail "two commits of one folder: $out"
case $out in *"asked at different commits"*) ;; *) fail "two commits of one folder: $out" ;; esac

[ -e "$dir/pwned" ] && fail "a file was written outside"
[ "$(ls "$dir/victim")" = keep ] || fail "a folder outside was changed"
cd / || exit 1
[ $bad = 0 ] && echo "package security: all passed"
exit $bad
