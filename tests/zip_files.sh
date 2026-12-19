#!/bin/bash
# The module zip against other tools, in both directions: names in other letters, long names, empty files and folders,
# a path of 400 characters, and, with FLEDGE_TEST_BIG set, an archive over 4 GB (needs 6 GB of disk). Python's zipfile and the tool of the system:
# tar on Windows and macOS (bsdtar), else unzip. Works only in a new temporary folder.
# Usage: tests/zip_files.sh [path to fledge]   (with FLEDGE_TEST_ZIP set, a missing libzip is a failure and not a SKIP)
here=$(cd "$(dirname "$0")" && pwd)
fledge=${1:-$here/../target/release/fledge}
case $fledge in /* | ?:*) ;; *) fledge=$PWD/$fledge ;; esac
win=; case $(uname -s) in MINGW* | MSYS*) win=1; export MSYS2_ARG_CONV_EXCL='*' PYTHONUTF8=1; PATH=$PATH:/c/msys64/mingw64/bin ;; esac # libzip of MSYS2
dir=$(mktemp -d) && [ -d "$dir" ] && cd "$dir" || { echo "FAIL no temporary folder"; exit 1; }
trap 'cd /; rm -rf "${dir:?}"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > z.fdg <<'END'
use fs
use zip

// pack ARCHIVE FOLDER; unpack ARCHIVE FOLDER; list ARCHIVE; read ARCHIVE NAME; gzip FILE TO; gunzip FILE TO; long FOLDER
fn main() {
	let a = args()
	if a[0]=="pack" {
		var files: [zip.File] = []
		for p in fs.walk(a[2])? {
			if !fs.is_dir(p) { push(files, zip.File { name: replace(slice(p, len(a[2])+1, len(p)), "\\", "/"), data: read_file(p) }) }
		}
		if let _ = zip.write(a[1], files) { print(len(files)) } else m { print(m) }
	} else if a[0]=="unpack" {
		if let n = zip.extract(a[1], a[2]) { print(n) } else m { print(m) }
	} else if a[0]=="gzip" {
		write_file(a[2], zip.compress(read_file(a[1]))?)
	} else if a[0]=="gunzip" {
		write_file(a[2], zip.decompress(read_file(a[1]))?)
	} else if a[0]=="read" {
		print(zip.read(a[1], a[2])?)
	} else if a[0]=="long" {
		let files = fs.walk(a[1])?
		let copy = fs.join(fs.dir(files[0]), "copy.txt")
		fs.copy(files[0], copy)?
		fs.append(copy, "!")?
		let sizes = fs.info(files[0])?.size==3&&fs.info(copy)?.size==4
		let there = file_exists(copy)&&join(fs.list(fs.dir(copy))?, " ")=="copy.txt end.txt"
		let first = read_file(files[0])
		fs.remove(a[1])?
		print($"{len(files)} {first} {sizes} {there} {fs.exists(a[1])}")
	} else {
		for e in zip.list(a[1])? { print(e.name+" "+str(e.size)) }
	}
}
END
"$fledge" build z.fdg -o z > log 2>&1 || {
    case $(cat log) in *FDG0009*"C library"*) [ -n "$FLEDGE_TEST_ZIP" ] || { echo "SKIP zip_files: libzip or zlib is missing"; exit 0; } ;; esac
    echo "FAIL build: $(cat log)"; exit 1
}
z() { out=$(./z "$@" 2>&1 | tr -d '\r'); }
cat > t.py <<'END'
import gzip, hashlib, os, random, sys, unicodedata, zipfile
def tree(d): # the tar of macOS writes names in another Unicode form
    return {unicodedata.normalize("NFC", k): v for k, v in files(d).items()}
def files(d):
    r = {}
    for at, ds, fs in os.walk(d):
        rel = os.path.relpath(at, d).replace("\\", "/")
        if rel != "." and not ds and not fs: r[rel + "/"] = ""
        for f in fs: r[f if rel == "." else rel + "/" + f] = hashlib.sha256(open(os.path.join(at, f), "rb").read()).hexdigest()
    return r
what, a, b = sys.argv[1:4]
if what == "make":  # the folder a, and the archive b of it with its empty folder
    rnd = random.Random(1)
    names = ["plain.txt", "empty", "папка/файл é.txt", "中文/文件.bin", "e\u0301/\U0001f600 x.txt", "a b/c'd (1).txt", "deep/" + "/".join(["ten-letter"] * 6) + "/end.txt", "n" * 100 + ".txt"]
    for i, n in enumerate(names):
        p = os.path.join(a, *n.split("/")); os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "wb").write(b"" if n == "empty" else rnd.randbytes(1000 * i + 70000 * (i % 3)) + b"\r\n\x00\x1a" * 50)
    os.makedirs(os.path.join(a, "void", "inner"))
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        for n in names: z.write(os.path.join(a, *n.split("/")), n)
        z.writestr("void/inner/", "")
elif what == "same":  # "files": empty folders do not count
    x, y = tree(a), tree(b)
    if sys.argv[4:] == ["files"]: x, y = ({k: v for k, v in t.items() if k[-1] != "/"} for t in (x, y))
    if x != y: sys.exit(f"differ: {sorted(set(x.items()) ^ set(y.items()))[:4]!r}")
elif what == "gzip": open(b, "wb").write(gzip.compress(open(a, "rb").read()))
elif what == "gunzip": open(b, "wb").write(gzip.decompress(open(a, "rb").read()))
elif what == "unpack":
    with zipfile.ZipFile(a) as z:
        if z.testzip(): sys.exit("damaged: " + z.testzip())
        z.extractall(b)
elif what == "long":
    with zipfile.ZipFile(a, "w") as z: z.writestr("/".join(["a-folder-with-a-name-of-forty-characters"] * int(b)) + "/end.txt", "end")
elif what == "big":
    part = bytes(range(256)) * 4096
    with zipfile.ZipFile(a, "w") as z:
        with z.open("big.bin", "w", force_zip64=True) as f:
            for i in range(4200): f.write(i.to_bytes(8, "little") + part[8:])
        z.writestr("after.txt", "after")
END
py=python3; command -v python3 > /dev/null || py=python
"$py" t.py make src theirs.zip > log 2>&1 || { echo "FAIL cannot make the files: $(tail -3 log)"; exit 1; }
same() { "$py" t.py same "$1" "$2" $4 > log 2>&1 || fail "$3: $(tail -1 log)"; }
# 1. of zipfile, unpacked by Fledge
z unpack theirs.zip got; [ "$out" = 8 ] || fail "unpack an archive of zipfile: $out"; same src got "an archive of zipfile"
[ -d got/void/inner ] || fail "the empty folder is missing"
# 2. of Fledge, unpacked by the others
z pack ours.zip src; [ "$out" = 8 ] || fail "pack: $out"
"$py" t.py unpack ours.zip py > log 2>&1 || fail "zipfile cannot unpack it: $(tail -1 log)"; same src py "an archive of Fledge, by zipfile" files
z list ours.zip; [ "$(printf '%s\n' "$out" | wc -l | tr -d ' ')" = 8 ] || fail "list: $out"
"$fledge" run z.fdg pack run.zip src > log 2>&1; "$py" t.py unpack run.zip run > log2 2>&1; same src run "pack with run ($(head -c 300 log))" files
"$fledge" build --release z.fdg -o zr > log 2>&1 || fail "build --release: $(cat log)"
./zr pack release.zip src > log 2>&1; "$py" t.py unpack release.zip release > log2 2>&1; same src release "pack in a release build ($(head -c 300 log))" files
f="src/中文/文件.bin"
z gzip "$f" a.gz; "$py" t.py gunzip a.gz a > log 2>&1 && cmp "$f" a || fail "gzip of Fledge, by Python: $out $(tail -1 log)"
"$py" t.py gzip "$f" b.gz; z gunzip b.gz b; cmp "$f" b || fail "gzip of Python, by Fledge: $out"
mkdir sys; tool=
if [ -n "$win" ] && [ -x /c/Windows/System32/tar.exe ]; then tool="tar of Windows"; /c/Windows/System32/tar.exe -xf ours.zip -C sys > log 2>&1
elif [ "$(uname -s)" = Darwin ]; then tool="tar of macOS"; /usr/bin/tar -xf ours.zip -C sys > log 2>&1
elif command -v unzip > /dev/null; then tool=unzip; unzip -q ours.zip -d sys > log 2>&1; fi
# tar of Windows started from MSYS cannot write names in other letters, from any archive: then it proves nothing here
if [ -n "$win" ] && [ -n "$tool" ]; then
    mkdir ctl; /c/Windows/System32/tar.exe -xf theirs.zip -C ctl > log2 2>&1
    "$py" t.py same src ctl files > /dev/null 2>&1 || { echo "SKIP zip_files: $tool: it cannot unpack the archive of zipfile either: $(head -1 log2)"; tool=other; }
fi
if [ "$tool" = other ]; then :; elif [ -n "$tool" ]; then same src sys "an archive of Fledge, by $tool ($(head -2 log))" files; else echo "SKIP zip_files: the tool of the system: there is none"; fi
if [ -n "$win" ]; then
    powershell -NoProfile -Command "Expand-Archive -LiteralPath '$(cygpath -w "$dir")\\ours.zip' -DestinationPath '$(cygpath -w "$dir")\\ps'" > log 2>&1; same src ps "an archive of Fledge, by PowerShell ($(head -2 log))" files
fi
# 3. a path of 400 characters, longer than Windows takes without more ado: unpacked, found, read, copied and removed
"$py" t.py long long.zip 9 > log 2>&1 || fail "cannot make long.zip: $(tail -1 log)"; z unpack long.zip long; [ "$out" = 1 ] || fail "a long path: $out"
z long long; [ "$out" = "1 end true true false" ] || fail "fs with a long path: $out"
# 4. over 4 GB: what lies behind is found and read; a file over 2 GB is more than a text holds: an error, nothing written
if [ -n "$FLEDGE_TEST_BIG" ]; then
    free=$(df -Pk . | awk 'NR == 2 { print int($4 / 1048576) }')
    if [ "$free" -lt 6 ]; then echo "SKIP zip_files: an archive over 4 GB: only $free GB free"
    else
        "$py" t.py big big.zip 0 > log 2>&1 || fail "cannot make the big archive: $(tail -1 log)"
        z list big.zip; [ "$out" = "big.bin 4404019200
after.txt 5" ] || fail "list over 4 GB: $out"
        z read big.zip after.txt; [ "$out" = after ] || fail "read behind 4 GB: $out"
        z unpack big.zip big; case $out in *"big.bin: larger than 2147483647 bytes"*) ;; *) fail "a file over 2 GB: $(printf '%s' "$out" | cut -c1-400)" ;; esac
        [ -z "$(find big -type f)" ] || fail "a file over 2 GB: something was written"
    fi
else
    echo "SKIP zip_files: an archive over 4 GB: FLEDGE_TEST_BIG is not set"
fi
[ $bad = 0 ] && echo "zip files: all passed"
exit $bad
