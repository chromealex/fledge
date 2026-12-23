#!/bin/bash
# `build --release --emit-c FILE` keeps the generated C, which builds the same program.
# Usage: tests/emit_c.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
round_boxes=$(realpath "$(dirname "$0")/round_boxes")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
printf 'fn main() {\n    print(6 * 7)\n}\n' > p.fdg
"$fledge" build --release --emit-c p.c p.fdg -o p > /dev/null || fail "build with --emit-c"
[ "$(./p)" = 42 ] || fail "program"
grep -q 'int main(int argc' p.c || fail "no C in p.c"
cc -O1 -w p.c -o q -lm -pthread && [ "$(./q)" = 42 ] || fail "the kept C does not build the same program"
# compiled by hand without Fledge's flags, a * b + c still has two roundings: the last bits are those of `fledge run`
cat > f.fdg <<'F'
fn main() {
	var s = 0.1
	let a = [1.1, 2.3, 3.7, 0.3, 9.1, 1.7]
	for i in 0..1000 {
		s = s*0.999+a[i%6]*1.00001
	}
	print(s)
}
F
want=$("$fledge" run f.fdg)
[ "$want" = 1914.3669566943547 ] || fail "f.fdg prints $want"
"$fledge" build --release --emit-c f.c f.fdg -o f > /dev/null || fail "build f.fdg with --emit-c"
for cc in cc gcc clang; do
    command -v $cc > /dev/null || { echo "SKIP emit_c with $cc: no $cc"; continue; }
    fma=
    case "$($cc -dumpmachine)" in
        *msvc*) echo "SKIP $cc: the kept C needs MinGW on Windows"; continue ;;
        x86_64-*) grep -qw fma /proc/cpuinfo 2>/dev/null && fma=-mfma ;;
    esac
    rm -f q q.exe
    $cc -O2 $fma -w f.c -o q -lm -pthread || { fail "$cc does not build the kept C"; continue; }
    [ "$(./q)" = "$want" ] || fail "$cc gives other last bits: $(./q), not $want"
done
"$fledge" build --emit-c p.c p.fdg -o p | grep -q FDG0000 || fail "--emit-c without --release"
"$fledge" build --release p.fdg --emit-c | grep -q "needs a file name" || fail "--emit-c without a file"
# A private state may keep records and immutable boxes across rounds.
# Check the fallback too: a release run alone would pass in both cases.
for src in "$round_boxes"/*.fdg; do
    name=$(basename "$src" .fdg)
    "$fledge" build --release --emit-c "$name.c" "$src" -o "$name" > /dev/null || { fail "build $name"; continue; }
    "./$name" || fail "run $name"
    case "$name" in
        cycles|escape|escape_enum|pressure)
            grep -Fq 'tn_release(round_mark)' "$name.c" || fail "no round cleanup in $name"
            grep -Fq 'tn_alloc_in(tn_sides, sizeof(S_Entry))' "$name.c" || fail "lost record in $name"
            ;;
        *)
            grep -Fq 'tn_release(round_mark)' "$name.c" && fail "unexpected round cleanup in $name"
            ;;
    esac
    # a `T?` of a struct is the struct itself: no box is made at all
    [ "$name" = escape ] && grep -Eq 'alloc(_in)?\([^;]*sizeof\(V' "$name.c" && fail "a box in $name"
    if [ "$name" = escape_enum ]; then
        grep -A1 ' f_wrap(.*) {$' "$name.c" | grep -Fq 'tn_alloc_in(tn_sides, sizeof(V' || fail "lost returned box"
        grep -A1 ' f_fresh(.*) {$' "$name.c" | grep -Fq 'tn_alloc(sizeof(V' || fail "retained a temporary box"
    fi
done
exit $bad
