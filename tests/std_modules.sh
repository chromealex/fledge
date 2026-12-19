#!/bin/bash
# Every module of std on this system: tests/std_modules/use_NAME.fdg uses it, calls it, and must work with `run`, `build` and
# `build --release`. A module that a system does not support says so with the error named here, and spec/stability.md
# tells it. A line per module: works, says so, or FAIL. A missing C library is a SKIP only outside of CI (lib/skip.sh).
# Usage: tests/std_modules.sh [path to fledge]
cd "$(dirname "$0")/.." || exit 1
. tests/lib/skip.sh
fledge=$(realpath "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
exe=; here=$dir
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*) sys=windows; exe=.exe; here=$(cygpath -m "$dir") ;;
Darwin) sys=macos ;;
*) sys=linux ;;
esac
bad=0
fail() { echo "FAIL $*"; bad=1; }

# no MODULE CODE TEXT WORD: this system does not support it; the error is CODE with TEXT, and the row in
# spec/stability.md has WORD
no() {
    local how out was=$bad
    bad=0
    grep "^| \`$1\` |" spec/stability.md | grep -qF -- "$4" || fail "$1: spec/stability.md does not say where it works ($4)"
    for how in "run" "build -o $here/no$exe" "build --release -o $here/no$exe"; do
        # shellcheck disable=SC2086
        out=$("$fledge" $how "tests/std_modules/use_$1.fdg" 2>&1) && fail "$1, $how: works here; the test says that it does not"
        grep -F "\"code\":\"$2\"" <<<"$out" | grep -qF -- "$3" || fail "$1, $how: not $2 ($3), but: ${out:0:600}"
    done
    [ $bad = 0 ] && echo "$1 on $sys: not supported, and the error $2 says so"
    [ $was = 0 ] || bad=1
}

for f in std/*.fdg; do
    m=$(basename "$f" .fdg)
    p=tests/std_modules/use_$m.fdg
    [ -f "$p" ] || { fail "$m: no $p that uses it"; continue; }
    case $m:$sys in
    js:* | webgl:* | webgpu:*) no "$m" FDG0017 "--target wasm32-browser" wasm32-browser; continue ;;
    objc:linux | objc:windows) no "$m" FDG0009 "only on macOS and iOS" macOS; continue ;;
    esac
    good=1
    for mode in run build release; do
        mkdir -p "$dir/$m.$mode"
        case $mode in
        run) out=$("$fledge" run "$p" "$here/$m.$mode" 2>&1) ;;
        build) out=$("$fledge" build -o "$here/$m$exe" "$p" 2>&1) && out=$("$dir/$m$exe" "$here/$m.$mode" 2>&1) ;;
        release) out=$("$fledge" build --release -o "$here/$m$exe" "$p" 2>&1) && out=$("$dir/$m$exe" "$here/$m.$mode" 2>&1) ;;
        esac
        out=${out//$'\r'/}
        [ "$out" = ok ] && continue
        good=0
        if lib_missing "$out"; then echo "SKIP module $m on $sys: no C library $lib"; break; fi
        fail "$m, $mode: ${out:0:900}"
    done
    [ $good = 1 ] && echo "$m on $sys: works"
done
for p in tests/std_modules/use_*.fdg; do
    m=${p##*/use_}; [ -f "std/${m%.fdg}.fdg" ] || fail "$p: there is no such module"
done
exit $bad
