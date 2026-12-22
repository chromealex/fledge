#!/bin/bash
# `delete x` (spec/delete.md): the programs of tests/delete in every mode. A line `//> TEXT` is a line of the output,
# `//> FDGxxxx LINE` the runtime error that ends the program. `// memory: N` is the most MB it may take,
# `// modes: ...` names the modes that can run it, if not all.
# Usage: tests/delete.sh [path to fledge] [name of a program ...]
cd "$(dirname "$0")/.." || exit 1
fledge=${1:-target/release/fledge}; shift
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
exe=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; esac
files=(tests/delete/*.fdg)
[ $# -gt 0 ] && files=("${@/#/tests/delete/}") && files=("${files[@]/%/.fdg}")
# runtime errors, and errors of the compiler
code='s/.*"runtime_error":{"code":"\(FDG[0-9]*\)".*"at":"\([0-9]*\)".*/\1 \2/; s/.*"errors":\[{"code":"\(FDG[0-9]*\)".*"at":"\([0-9]*\):.*/\1 \2/'
for f in "${files[@]}"; do
    n=$(basename "$f" .fdg)
    sed -n 's|^//> ||p' "$f" > "$tmp/want"
    modes=$(sed -n 's|^// modes: ||p' "$f")
    for mode in ${modes:-run interpret build release}; do
        case $mode in
            run) run=("$fledge" run "$f") ;;
            interpret) run=("$fledge" run --interpret "$f") ;;
            *) flag=(); [ $mode = release ] && flag=(--release)
                "$fledge" build "${flag[@]}" "$f" -o "$tmp/$n$exe" > "$tmp/log" 2>&1 || { printf '#!/bin/bash\ncat "%s"\n' "$tmp/log" > "$tmp/$n$exe"; chmod +x "$tmp/$n$exe"; }
                run=("$tmp/$n$exe") ;;
        esac
        "${run[@]}" 2>&1 | tr -d '\r' | sed "$code" > "$tmp/got"
        cmp -s "$tmp/want" "$tmp/got" || { fail "$n: $mode"; diff "$tmp/want" "$tmp/got" | head -10; }
        max=$(sed -n 's|^// memory: ||p' "$f")
        if [ -n "$max" ] && [ "$(uname)" = Darwin ]; then
            got=$(/usr/bin/time -l "${run[@]}" 2>&1 | awk '/peak memory/ { print int($1 / 1000000) }')
            [ "$got" -le "$max" ] || fail "$n: $mode takes $got MB, more than $max"
        fi
    done
done
[ $bad = 0 ] && echo "delete: ok"
exit $bad
