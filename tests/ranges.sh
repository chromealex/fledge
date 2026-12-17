#!/bin/bash
# An `if` narrows what a local can hold, so some overflow checks are left out. Those that remain must still
# stop the program, in all three modes.
# Usage: tests/ranges.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
cat > p.fdg <<'FLEDGE'
fn up(n: int) -> int {
    if n < 0 {
        return 0
    }
    return n + 1
}
fn down(n: int) -> int {
    if n >= 10 {
        return n
    } else {
        return n - 1
    }
}
fn both(n: int, m: int) -> int {
    if n > 100 || n < -100 {
        return 0
    }
    return n * m
}
fn inside(n: int) -> int {
    if !(n < 5 && n > -5) {
        return n - 1
    }
    return n * 400000000
}
fn main() {
    let a = args()
    let n = int(a[1])
    if a[0] == "up" {
        print(up(n))
    } else if a[0] == "down" {
        print(down(n))
    } else if a[0] == "both" {
        print(both(n, 30000000))
    } else {
        print(inside(n))
    }
}
FLEDGE
"$fledge" build p.fdg -o fast > /dev/null && "$fledge" build --release p.fdg -o release > /dev/null || { echo "FAIL build"; exit 1; }
for mode in run build release; do
    case $mode in run) cmd=("$fledge" run p.fdg);; build) cmd=(./fast);; *) cmd=(./release);; esac
    # name, arguments, wanted output or runtime error code
    while read -r name f n want; do
        out=$("${cmd[@]}" "$f" "$n" 2>&1)
        case $want in
            FDG*) [[ $out == *"\"code\":\"$want\""* ]] ;;
            *) [ "$out" = "$want" ] ;;
        esac || { echo "FAIL [$mode] $name: $out"; bad=1; }
    done <<'CASES'
up-small up 5 6
up-negative up -7 0
up-largest up 2147483647 FDG1017
down-small down 3 2
down-large down 2147483647 2147483647
down-smallest down -2147483648 FDG1017
both-fits both 50 1500000000
both-over both 100 FDG1017
both-out both 101 0
inside-fits inside 4 1600000000
inside-over inside 5 4
inside-smallest inside -2147483648 FDG1017
CASES
done
exit $bad
