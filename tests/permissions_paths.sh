#!/bin/bash
# Which folder a path is in, for `allow read:./data` (spec/permissions.md, Limits and Checks at run time): `..`, links and
# links to links, links that lead nowhere, parts that do not exist yet; on Windows also junctions, `\`, upper and lower
# case, short names and `\\?\` names. Works only in a new temporary folder.
# Usage: tests/permissions_paths.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
case $fledge in /* | ?:*) ;; *) fledge=$PWD/$fledge ;; esac
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' ;; esac
dir=$(mktemp -d) && cd "$dir" || { echo "FAIL no temporary folder"; exit 1; }
trap 'cd /; rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > p.fdg <<'END'
use fs
allow fs:./data

fn main() {
	let a = args()
	if a[0]=="read" {
		print(read_file(a[1]))
	} else if a[0]=="write" {
		write_file(a[1], "new")
		print("done")
	} else if a[0]=="rename" {
		if let _ = fs.rename(a[1], a[2]) { print("done") } else m { print(m) }
	} else {
		if let _ = fs.remove(a[1]) { print("done") } else m { print(m) }
	}
}
END
"$fledge" build p.fdg -o p > b.log 2>&1 || { echo "FAIL build: $(cat b.log)"; exit 1; }
# t NAME WANT ARGS: what the program prints, with fledge run and built; WANT no: FDG1027
t() {
    local name=$1 want=$2; shift 2
    for m in run built; do
        [ $m = run ] && out=$("$fledge" run p.fdg "$@" 2>&1) || { [ $m = built ] && out=$(./p "$@" 2>&1); }
        out=$(printf '%s' "$out" | tr -d '\r')
        case $want in
        no) case $out in *'"code":"FDG1027"'*) ;; *) fail "$name ($m) was allowed: $out" ;; esac ;;
        *) [ "$out" = "$want" ] || fail "$name ($m): $out" ;;
        esac
    done
}
link() {
    if [ -n "$win" ]; then cmd /d /c mklink /J "$(cygpath -w "$dir/$2")" "$(cygpath -w "$dir/$1")" > /dev/null 2>&1; else ln -s "$dir/$1" "$2"; fi
    [ -e "$2" ] || fail "cannot make the link $2"
}
mkdir -p "data/a long folder name" other/sub nowhere
echo in > data/in.txt; echo in > "data/a long folder name/in.txt"; echo out > other/out.txt; echo out > other/sub/out.txt; echo out > out.txt
link other data/away; link data/away data/again; link "data/a long folder name" data/near; link data todata
link nowhere data/dangling; rmdir nowhere

t "inside" in read data/in.txt
t "a link inside that stays inside" in read data/near/in.txt
t "a link outside that leads inside" in read todata/in.txt
t "outside" no read out.txt
t "a link that leads outside" no read data/away/out.txt
t "below a link that leads outside" no read data/away/sub/out.txt
t "a link to a link that leads outside" no read data/again/out.txt
t "with .." no read data/../out.txt
t "with .. after a missing folder" no read data/missing/../../out.txt
t "write to a missing file inside" done write data/new.txt
t "write to a missing file behind a link" no write data/away/new.txt
t "write to a missing folder behind a link" no write data/away/x/y/new.txt
t "write through a link that leads nowhere" no write data/dangling/new.txt
t "write to what a link that leads nowhere names" no write data/dangling
t "remove behind a link" no remove data/away/out.txt
t "remove a folder behind a link" no remove data/away/sub
t "rename to behind a link" no rename data/in.txt data/away/in.txt
t "rename from behind a link" no rename data/away/out.txt data/out.txt
t "remove a link outside" no remove todata
t "a folder whose name only starts the same" no write data2/new.txt

if [ -n "$win" ]; then
    w=$(cygpath -w "$dir")
    t "with \\" in read 'data\in.txt'
    t "upper case" in read DATA/IN.TXT
    t "absolute, with \\" in read "$w\\data\\in.txt"
    t "\\\\?\\ inside" in read "\\\\?\\$w\\data\\in.txt"
    t "\\\\?\\ outside" no read "\\\\?\\$w\\out.txt"
    t "\\\\?\\ through a junction" no read "\\\\?\\$w\\data\\away\\out.txt"
    t "\\\\.\\ through a junction" no read "\\\\.\\$w\\data\\away\\out.txt"
    t "//?/ through a junction" no read "//?/$(cygpath -m "$dir")/data/away/out.txt"
    t "a junction, with \\" no read 'data\away\out.txt'
    t "a junction, in upper case" no read 'DATA\AWAY\out.txt'
    t "remove with .. and \\" no remove 'data/x\..\..\out.txt'
    t "rename with .. and \\" no rename data/in.txt 'data/x\..\..\moved.txt'
    t "remove through a junction, with \\" no remove 'data\away\out.txt'
    t "remove of dots and a space" no remove 'data\.. '
    t "another drive, missing" no read 'Q:\x.txt'
    t "a device" no read '\\.\PhysicalDrive0'
    t "a stream behind a junction" no write 'data/away/out.txt:more'
    link other "data/a long junction name"
    short=$(cygpath -d "$dir/data/a long folder name"); behind=$(cygpath -d "$dir/data/a long junction name")
    case ${short##*\\},${behind##*\\} in
    ALONG*'~'*,ALONG*'~'*)
        t "a short name inside" in read "$short\\in.txt"
        t "a junction by its short name" no read "$behind\\out.txt"
        [ "$(cat "$behind\\out.txt")" = out ] || fail "the short name of the junction does not lead outside, so it tests nothing: $behind" ;;
    *) echo "SKIP permissions_paths: short names, which this volume does not have: $short $behind" ;;
    esac
fi
for f in other/out.txt other/sub/out.txt out.txt; do [ "$(cat $f 2>&1)" = out ] || fail "$f was changed"; done
[ ! -e other/new.txt ] && [ ! -e other/x ] && [ ! -e nowhere ] && [ ! -e moved.txt ] || fail "a file was made outside"
[ "$("$fledge" run p.fdg remove data/away 2>&1 | tr -d '\r')" = done ] && [ "$(./p remove data/near 2>&1 | tr -d '\r')" = done ] || fail "remove a link inside"
[ ! -e data/away ] && [ ! -e data/near ] && [ -f other/out.txt ] && [ -f "data/a long folder name/in.txt" ] || fail "remove a link inside takes only the link"
[ $bad = 0 ] && echo "permissions of paths: all passed"
exit $bad
