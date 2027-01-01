#!/bin/bash
# Windows: a program of so many parts that their object files do not fit into one command line (32767 characters) links
# (object_args in src/main.rs). A cache folder with a long name makes 30,000 lines enough.
# Usage: tests/many_parts.sh [path to fledge]
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) ;; *) echo "SKIP tests/many_parts.sh: only Windows has the limit"; exit 0 ;; esac
cd "$(dirname "$0")/.." || exit 1
fledge=$(realpath "${1:-target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
long=$(cygpath -m "$dir")/$(printf 'a folder with a long name %.0s' 1 2 3 4 5)
long=${long% }
mkdir -p "$long"
python3 bench/scale/gen.py 30k "$dir/p" > "$dir/log" 2>&1 || { cat "$dir/log"; echo "FAIL many_parts: gen.py"; exit 1; }
FLEDGE_CACHE=$long "$fledge" build --release "$dir/p/main.fdg" -o "$dir/p.exe" > "$dir/log" 2>&1 || { echo "FAIL many_parts: $(head -c 600 "$dir/log")"; exit 1; }
n=$(ls "$long" | grep -c '\.o$')
size=$((n * (${#long} + 37)))
[ "$size" -gt 32767 ] || { echo "FAIL many_parts: $n parts make only $size characters, the test needs a larger program"; exit 1; }
"$dir/p.exe" > "$dir/a" && "$fledge" run "$dir/p/main.fdg" > "$dir/b" && cmp "$dir/a" "$dir/b" || { echo "FAIL many_parts: another output than fledge run"; exit 1; }
echo "many_parts: ok, $n parts, $size characters"
