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
// never negative: the halves are shifts
fn search(n: int) -> int {
    var lo = 0
    var hi = 1000
    while lo < hi {
        let mid = (lo + hi) / 2
        if mid * 3 < n {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    return lo
}
// starts at 0 and goes below it
fn below(n: int) -> int {
    var x = 0
    var half = 0
    for i in 0..3 {
        half = x / 2
        x = x - n
    }
    return half * 100 + x % 5
}
// each is stored in the other, and only one of them ever goes below 0
fn swap(n: int) -> int {
    var a = 7
    var b = 9
    for i in 0..4 {
        let t = a
        a = b
        b = t
        if i == 1 {
            b = b - n
        }
    }
    return a / 2 * 1000 + b / 2
}
// a long wraps, so a sum of positive numbers can be negative
fn wraps(n: int) -> long {
    var x = 1
    var y: long = 1
    for i in 0..n {
        y = y * 3 + x
    }
    return y / 4 + y % 7
}
// counting up without an end must stop
fn climbs(n: int) -> int {
    var x = 1
    while x > 0 {
        x = x + n
    }
    return x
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
    } else if a[0] == "search" {
        print(search(n))
    } else if a[0] == "below" {
        print(below(n))
    } else if a[0] == "swap" {
        print(swap(n))
    } else if a[0] == "wraps" {
        print(wraps(n))
    } else if a[0] == "climbs" {
        print(climbs(n))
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
search-500 search 500 167
search--3 search -3 0
search-9999 search 9999 1000
below-3 below 3 -304
below--3 below -3 304
below-8 below 8 -804
swap-2 swap 2 3003
swap-30 swap 30 2990
swap--30 swap -30 3019
wraps-5 wraps 5 91
wraps-41 wraps 41 -157684413843118817
wraps-45 wraps 45 1062620533989540032
wraps-47 wraps 47 340212769051084474
climbs-over climbs 1000000 FDG1017
inside-smallest inside -2147483648 FDG1017
CASES
done
exit $bad
