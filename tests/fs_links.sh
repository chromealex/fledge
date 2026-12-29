#!/bin/bash
# The module fs and links to folders: remove takes the link away, also with separators at its end, and walk does not go
# in; the files behind a link stay. fs.copy sees through links that a copy would go onto or into itself.
# On Windows the links are junctions, and symbolic links where the user may make them
# (a mounted volume is the same kind of reparse point as a junction). Also: make_dir with whole paths, and zip.extract
# with links in the target folder and in the archive. Works only in a new temporary folder.
# With FLEDGE_TEST_ZIP set, a missing libzip is a failure and not a SKIP.
# Usage: tests/fs_links.sh [path to fledge]
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*'; PATH=$PATH:/c/msys64/mingw64/bin ;; esac # libzip of MSYS2
dir=$(mktemp -d) && [ -d "$dir" ] || { echo "FAIL no temporary folder"; exit 1; }
trap 'rm -rf "$dir"' EXIT
d=$dir; [ -n "$win" ] && d=$(cygpath -m "$dir")
py=python3; command -v python3 > /dev/null || py=python
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > "$dir/t.fdg" <<'END'
use fs

fn main() {
	let what = args()[0]
	let at = args()[1]
	if what=="make" {
		fs.make_dir(at)?
		print(fs.is_dir(at))
	} else if what=="walk" {
		print(len(fs.walk(at)?))
		assert !fs.is_link(at)&&fs.is_link(fs.join(at, "link"))&&!fs.is_link(fs.join(at, "link/sub"))
		// walk_info takes the same files, each with the details of what it leads to
		let found = fs.walk_info(at)?
		print(len(found)==len(fs.walk(at)?)&&all(found, f => (fs.info(f.path)??fs.Info { size: -1, modified: 0.0, is_dir: false, is_file: false, mode: 0 }).size==f.info.size))
		var paths: [str] = []
		for f in fs.files(at)? { push(paths, f.path) }
		print(join(paths, ",")==join(fs.walk(at)?, ","))
	} else if what=="is" {
		print($"{fs.is_link(at)} {fs.is_dir(at)} {fs.real(at)?==fs.real(args()[2])?}")
	} else if what=="rename" {
		if let _ = fs.rename(at, args()[2]) { print("renamed") } else e { print("refused") }
	} else if what=="copy" {
		if let _ = fs.copy(at, args()[2]) { print("copied") } else { print("refused") }
	} else {
		if let _ = fs.remove(at) { print("removed") } else { print("refused") }
	}
}
END
cat > "$dir/n.fdg" <<'END'
use fs

// what WASI does not have, and hard links, which Android does not let programs make
fn main() {
	let d = fs.real(args()[0])?
	let f = fs.join(d, "a b é.txt")
	fs.write(f, "one")?
	fs.make_dir(fs.join(d, "in"))?
	assert fs.real(fs.join(d, "in/../a b é.txt"))?==f
	assert fs.real(fs.join(d, "in/."))?==fs.join(d, "in")
	let g = fs.join(d, "in/second")
	fs.link(f, g)?
	fs.append(g, " two")?
	assert read_file(f)=="one two"&&!fs.is_link(g)
	fs.write(fs.join(d, "other"), "other")?
	if let _ = fs.link(fs.join(d, "other"), g) { assert false } else e { assert starts_with(e, "fs: cannot link ") }
	assert read_file(g)=="one two"
	fs.sync(d)?
	assert fs.free_space(d)?>0&&fs.free_space(f)?>0
	print("done")
}
END
mkdir "$dir/names"; out=$("$fledge" run "$d/n.fdg" "$d/names" 2>&1 | tr -d '\r'); [ "$out" = done ] || fail "names of files: $out"
cat > "$dir/z.fdg" <<'END'
use zip

fn main() {
	if let n = zip.extract(args()[0], args()[1]) { print(n) } else m { print(m) }
}
END
rename() { out=$("$fledge" run "$d/t.fdg" rename "$1" "$2" 2>&1 | tr -d '\r'); [ "$out" = "$3" ] || fail "$4: $out"; }
copy() { out=$("$fledge" run "$d/t.fdg" copy "$1" "$2" 2>&1 | tr -d '\r'); [ "$out" = "$3" ] || fail "$4: $out"; }
is() { out=$("$fledge" run "$d/t.fdg" is "$1" "$2" 2>&1 | tr -d '\r'); [ "$out" = "$3" ] || fail "$4: $out"; }
run() { out=$("$fledge" run "$d/t.fdg" "$1" "$2" 2>&1 | tr -d '\r'); [ "$out" = "$3" ] || fail "$4: $out"; }
# a link of kind $1 at $3 to the folder $2; kind file: to the file $2
link() {
    if [ -z "$win" ]; then ln -s "$2" "$3"; return; fi
    if [ "$1" = file ]; then cmd /d /c mklink "$(cygpath -w "$3")" "$(cygpath -w "$2")" > /dev/null 2>&1; return; fi
    cmd /d /c mklink "$1" "$(cygpath -w "$3")" "$(cygpath -w "$2")" > /dev/null 2>&1
}
fresh() { mkdir -p "$dir/keep/sub" "$dir/top/in"; echo x > "$dir/keep/sub/file"; echo y > "$dir/keep/other"; echo z > "$dir/top/in/own"; }
stays() {
    [ "$(cat "$dir/keep/sub/file" 2>&1)" = x ] && [ "$(cat "$dir/keep/other" 2>&1)" = y ] || { fail "$1: the files behind the link are gone"; fresh; }
    [ ! -e "$dir/keep/new" ] || { fail "$1: wrote through a link"; rm "$dir/keep/new"; }
}
gone() { [ ! -e "$2" ] && [ ! -L "$2" ] || fail "$1: is still there"; }
# archives: one that writes to link/new, and one that has the link itself before that
"$py" - "$d" <<'END' || fail "cannot make the archives"
import stat, sys, zipfile
d = sys.argv[1]
with zipfile.ZipFile(d + "/plain.zip", "w") as z:
    z.writestr("link/new", "evil")
with zipfile.ZipFile(d + "/letters.zip", "w") as z:
    z.writestr("\u043f\u0430\u043f\u043a\u0430 \u00e9/new", "evil")
for i, n in enumerate(["x./new", "x /new", "nul", "a/COM1.txt", "con .txt", "a/.. /b", "a?b", "a\tb"]):
    with zipfile.ZipFile(d + f"/odd{i}.zip", "w") as z:
        z.writestr(n, "evil")
with zipfile.ZipFile(d + "/file.zip", "w") as z:
    z.writestr("link", "evil")
with zipfile.ZipFile(d + "/linked.zip", "w") as z:
    i = zipfile.ZipInfo("link")
    i.create_system = 3
    i.external_attr = (stat.S_IFLNK | 0o777) << 16
    z.writestr(i, d + "/keep")
    z.writestr("link/new", "evil")
END
unzip_() { out=$("$fledge" run "$d/z.fdg" "$d/$1" "$2" 2>&1 | tr -d '\r'); }
# without links the archive is unpacked: only then do the refusals below mean something
zip=1; unzip_ plain.zip "$d/free"
case $out in
*FDG0009*) zip=; echo "SKIP fs_links: zip.extract, libzip or zlib is missing"; [ -z "$FLEDGE_TEST_ZIP" ] || fail "FLEDGE_TEST_ZIP is set, but: $out" ;;
*) [ "$out" = 1 ] && [ "$(cat "$dir/free/link/new")" = evil ] || fail "zip.extract into a free folder: $out" ;;
esac

kinds=/J; [ -n "$win" ] && kinds="/J /D"
for k in $kinds; do
    fresh
    if ! link $k "$dir/keep" "$dir/top/link" || [ ! -f "$dir/top/link/sub/file" ]; then
        [ $k = /D ] && { echo "SKIP fs_links: symbolic links to folders, which this user may not make"; continue; }
        fail "cannot make a link"; continue
    fi
    link $k "$dir/top/link" "$dir/top/second" # a link to a link
    is "$d/top/link" "$d/keep" "true true true" "$k is_link"; is "$d/top/second/" "$d/keep" "true true true" "$k is_link of a link to a link"
    is "$d/top/link/sub" "$d/keep/sub" "false true true" "$k is_link behind a link"
    run walk "$d/top" "3
true
true" "$k walk"
    run remove "$d/top" removed "$k a folder with links in it"; stays "$k a folder with links in it"; gone "$k the folder" "$dir/top"
    ends=("" / //); [ -n "$win" ] && ends+=('\' '/\')
    for name in link second; do
        for e in "${ends[@]}"; do
            fresh; link $k "$dir/keep" "$dir/top/link"; link $k "$dir/top/link" "$dir/top/second"
            run remove "$d/top/$name$e" removed "$k $name$e"
            stays "$k $name$e"; gone "$k $name$e" "$dir/top/$name"
            [ -f "$dir/top/in/own" ] || fail "$k $name$e: more is gone than the link"
            run remove "$d/top" removed "$k the rest after $name$e"; stays "$k the rest after $name$e"
        done
        for e in /. /./ /.. /../; do
            fresh; link $k "$dir/keep" "$dir/top/link"; link $k "$dir/top/link" "$dir/top/second"
            run remove "$d/top/$name$e" refused "$k $name$e"
            stays "$k $name$e"; [ -f "$dir/top/in/own" ] || fail "$k $name$e: files are gone"
            run remove "$d/top" removed "$k the rest after $name$e"; stays "$k the rest after $name$e"
        done
    done
    # a copy of a folder into itself through a link would never end, and one of a file onto itself would empty it
    fresh; link $k "$dir/keep" "$dir/top/link"
    for to in "$d/top/link" "$d/top/link/new" "$d/top/link/sub/new"; do copy "$d/keep" "$to" refused "$k copy of a folder into itself: $to"; done
    copy "$d/top/link/other" "$d/keep/other" refused "$k copy of a file onto itself"
    copy "$d/top" "$d/keep/new" refused "$k copy of a folder with a link to where the copy goes"; rm -rf "$dir/keep/new"
    stays "$k copy"
    if [ -n "$zip" ]; then
        unzip_ plain.zip "$d/top"; case $out in *"goes through the link"*) ;; *) fail "$k zip.extract into a folder with a link: $out" ;; esac
    fi
    stays "$k zip.extract into a folder with a link"
    run remove "$d/top" removed "$k at the end"; stays "$k at the end"
done
# a link renamed onto the file that it leads to would take its place and lead to itself
fresh
if link file "$dir/keep/other" "$dir/top/file" && [ -f "$dir/top/file" ]; then
    rename "$d/top/file" "$d/keep/other" refused "rename of a link onto its file"; stays "rename of a link onto its file"
    rename "$d/top/file" "$d/top/file" renamed "rename of a link onto itself"
    link file "$dir/keep/other" "$dir/top/two"
    rename "$d/top/file" "$d/top/two" renamed "rename of a link onto another link"; stays "rename of a link onto another link"
    rename "$d/top/two" "$d/top/in/own" renamed "rename of a link onto another file"; stays "rename of a link onto another file"
    [ "$(cat "$dir/top/in/own")" = y ] || fail "rename of a link onto another file: it leads elsewhere"
    run remove "$d/top" removed "the renamed links"; stays "the renamed links"
else
    echo "SKIP fs_links: symbolic links to files, which this user may not make"
fi
if [ -n "$zip" ]; then
    fresh; unzip_ linked.zip "$d/unpacked"; stays "zip.extract of an archive with a link"
    [ ! -L "$dir/unpacked/link" ] || fail "zip.extract made the link of the archive"
fi
if [ -n "$zip" ]; then # a name in other letters: unpacked where there is no link, refused where there is one
    unzip_ letters.zip "$d/free"; [ "$out" = 1 ] && [ "$(cat "$dir/free/папка é/new")" = evil ] || fail "zip.extract of a name in other letters: $out"
    fresh; link /J "$dir/keep" "$dir/top/папка é" && [ -f "$dir/top/папка é/sub/file" ] || fail "cannot make a link in other letters"
    unzip_ letters.zip "$d/top"; case $out in *"goes through the link"*) ;; *) fail "zip.extract through a link in other letters: $out" ;; esac
    stays "zip.extract through a link in other letters"; run remove "$d/top" removed "a link in other letters"; stays "a link in other letters"
    if [ -n "$win" ]; then
        for i in 0 1 2 3 4 5 6 7; do unzip_ odd$i.zip "$d/odd$i"; case $out in *"unsafe name"*) ;; *) fail "zip.extract of odd name $i: $out" ;; esac; [ ! -e "$dir/odd$i" ] || fail "odd name $i: something was made"; done
    fi
fi
# links to files
fresh
if link file "$dir/keep/other" "$dir/top/link" && [ "$(cat "$dir/top/link")" = y ]; then
    if [ -n "$zip" ]; then
        unzip_ file.zip "$d/top"; case $out in *"goes through the link"*) ;; *) fail "zip.extract onto a link to a file: $out" ;; esac
        stays "zip.extract onto a link to a file"
    fi
    run remove "$d/top/link" removed "a link to a file"; stays "a link to a file"; gone "a link to a file" "$dir/top/link"
    link file "$dir/keep/other" "$dir/top/link"
    copy "$d/keep/other" "$d/top/link" refused "copy onto a link to the file"; copy "$d/top/link" "$d/keep/other" refused "copy of a link onto its file"
    stays "copy of a file and a link to it"; run remove "$d/top" removed "a folder with a link to a file"; stays "a folder with a link to a file"
else
    echo "SKIP fs_links: links to files, which this user may not make"
fi
fresh
run remove "$d/top/in/." refused "a folder, with . at its end"; [ -f "$dir/top/in/own" ] || fail "remove of top/in/.: the file is gone"
run remove "$d/top/in//" removed "a folder, with // at its end"; gone "top/in//" "$dir/top/in"
run make "$d/new/a/b" true make_dir; run make "$d/new/a/b/" true "make_dir again"
[ -n "$win" ] && run make "$(cygpath -w "$dir/new")\\c\\d" true 'make_dir with \'
[ $bad = 0 ] && echo "fs links: all passed"
exit $bad
