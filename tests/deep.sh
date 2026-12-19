#!/bin/bash
# Code that is nested very deep, or has chains of thousands of links: it works or gives FDG0002, and no command, no
# language server and no host program crashes. tests/deep/deep.py has the cases.
# Usage: tests/deep.sh [path to fledge]; libfledge.a is next to it.
root=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$root/target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
bad=0
python3 "$root/tests/deep/deep.py" "$fledge" "$dir" || bad=1
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*) echo "SKIP deep code in a host program: the test uses pthreads" ;;
*)
    libs="-lm -lpthread"
    [ "$(uname)" = Linux ] && libs="$libs -ldl"
    cc -O2 -Wall -I"$root/include" "$root/tests/deep/host.c" "$(dirname "$fledge")/libfledge.a" $libs -o "$dir/host" || { echo "FAIL build host.c"; exit 1; }
    python3 - "$dir" <<'PY'
import sys
d = sys.argv[1]
for name, e in (("sum", "a+" * 2000 + "a"), ("nested", "(" * 190 + "a" + ")" * 190), ("calls", "abs(" * 190 + "a" + ")" * 190), ("more", "a+" * 20000 + "a"), ("deeper", "(" * 20000)):
    open(f"{d}/{name}.txt", "w").write(f"fn f() -> int {{\n\tlet a = 1\n\treturn {e}\n}}\n")
PY
    got=$("$dir/host" "$dir"/{sum,nested,calls,more,deeper}.txt 2>&1 | sed 's/.*"code":"\(FDG[0-9]*\)".*/\1/'; echo "exit ${PIPESTATUS[0]}")
    want='2001
1
1
FDG0002
FDG0002
exit 0'
    [ "$got" = "$want" ] || { echo "FAIL in a host program: $got"; bad=1; }
    ;;
esac
[ $bad = 0 ] && echo "deep code tests passed"
exit $bad
