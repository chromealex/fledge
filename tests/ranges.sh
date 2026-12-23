#!/bin/bash
# An `if` narrows what a local can hold, so some overflow checks are left out; so does a loop condition for the
# variables of a loop (src/loop_ranges.rs). Those that remain must still stop the program, in all three modes.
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
fn count(n: int) -> int {
    var i = 0
    while i < n {
        i += 1
    }
    return i
}
fn steps(n: int) -> int {
    var i = 0
    var k = 0
    while i < n {
        i += 2
        k += 1
    }
    return k
}
fn search(n: int) -> int {
    var lo = n - 10
    var hi = n
    while lo < hi {
        let mid = lo + (hi - lo) / 2
        if mid < n - 3 {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    return lo
}
fn skips(n: int) -> int {
    var i = 0
    var s = 0
    while i < 100 {
        i += 1
        if i % 2 == 0 {
            continue
        }
        s += n
    }
    return s
}
fn later(n: int) -> int {
    var i = n
    var j = 0
    while j < 3 {
        let f: fn(int) -> int = x => x + 1
        i = f(i)
        j += 1
    }
    return i
}
fn deep(n: int) -> int {
    var i = 0
    for k in 0..3 {
        while i < n {
            i += 1
        }
        i = i * 2
    }
    return i
}
fn main() {
    let a = args()
    let n = int(a[1])
    if a[0] == "count" {
        print(count(n))
    } else if a[0] == "steps" {
        print(steps(n))
    } else if a[0] == "search" {
        print(search(n))
    } else if a[0] == "skips" {
        print(skips(n))
    } else if a[0] == "later" {
        print(later(n))
    } else if a[0] == "deep" {
        print(deep(n))
    } else if a[0] == "up" {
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
count-largest count 2147483647 2147483647
steps-small steps 7 4
steps-largest steps 2147483647 FDG1017
search-fits search 100 97
search-largest search 2147483647 2147483644
search-smallest search -2147483640 FDG1017
skips-fits skips 40000000 2000000000
skips-over skips 50000000 FDG1017
later-fits later 5 8
later-over later 2147483646 FDG1017
deep-fits deep 5 40
deep-over deep 1073741824 FDG1017
CASES
done
exit $bad
