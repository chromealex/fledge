#!/bin/bash
# Deep folders (std/fs.c): fs.remove takes a tree deeper than the files a process may have open, without recursion;
# fs.walk of a tree whose paths are longer than the system takes is an error, not a list without those files.
# Usage: tests/fs_deep.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
case "$(uname -s)" in MINGW* | MSYS*) echo "SKIP fs_deep: Windows removes folders another way (std/fs.fdg)"; exit 0 ;; esac
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
# 300 levels with a file in each, made with relative names
mkdir deep && (cd deep && for i in $(seq 1 300); do mkdir d && touch d/f && cd d || exit 1; done)
printf 'use fs\n\nfn main() {\n\tprint(len(fs.walk("deep")?))\n\tfs.remove("deep")?\n\tprint(fs.exists("deep"))\n}\n' > rm.fdg
"$fledge" build rm.fdg -o rm.x > log 2>&1 || fail "build rm: $(head -c 300 log)"
out=$( (ulimit -n 64; ./rm.x) 2>&1)
[ "$out" = $'300\nfalse' ] || fail "remove a tree of 300 levels with 64 open files: $(printf '%s' "$out" | head -c 300)"
[ -e deep ] && rm -rf deep
# 50 levels of names of 100 letters: paths of 5,000 bytes, longer than PATH_MAX (1024 on macOS, 4096 on Linux)
long=$(printf 'a%.0s' $(seq 1 100))
mkdir long && (cd long && touch top && for i in $(seq 1 50); do mkdir "$long" && cd "$long" || exit 1; done && touch f)
printf 'use fs\n\nfn main() {\n\tmatch fs.walk("long") {\n\t\tok(found) => print(len(found))\n\t\terr(e) => print("error")\n\t}\n\tfs.remove("long")?\n\tprint(fs.exists("long"))\n}\n' > long.fdg
out=$("$fledge" run long.fdg 2>&1)
[ "$out" = $'error\nfalse' ] || fail "walk and remove of paths over PATH_MAX: $(printf '%s' "$out" | head -c 300)"
[ $bad = 0 ] && echo "fs deep: all passed"
exit $bad
