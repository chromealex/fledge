#!/bin/bash
# A value that does not fit in a u32 item or field stops a program that uses vector types too (FDG1017); it used to
# be stored wrapped at 32 bits, as GPU code does.
# Usage: tests/shader_u32.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
n=0
for line in 'b[0] += (-166)' 'b[0] -= 6' 'b[1] *= 5000000000' 's.n += (-166)' 's.n -= 6' 'b[0] = b[0]-6'; do
    n=$((n + 1))
    printf 'struct U {\n\tn: u32\n}\nfn main() {\n\tlet v = vec2(1.0)\n\tlet b: [u32] = [5, 1]\n\tlet s = U { n: 5 }\n\t%s\n\tprint(b[0]+s.n)\n\tprint(v.x)\n}\n' "$line" > p$n.fdg
    "$fledge" build p$n.fdg -o fast > log && "$fledge" build --release p$n.fdg -o release > log || { echo "FAIL build $line: $(cat log)"; bad=1; continue; }
    for cmd in "$fledge run p$n.fdg" "$fledge run --interpret p$n.fdg" ./fast ./release; do
        out=$($cmd 2>&1)
        [[ $? = 101 && $out == *'"code":"FDG1017"'* ]] || { echo "FAIL [$cmd] $line: $out"; bad=1; }
    done
done
exit $bad
