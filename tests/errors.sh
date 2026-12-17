#!/bin/bash
# An error that main or a test does not handle stops with FDG1018 and its message, in all three modes.
# Usage: tests/errors.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0

cat > p.fdg <<'FLEDGE'
enum Kind { NotFound, Denied(str) }

fn half(n: int) -> int! {
    if n % 2 != 0 {
        fail("odd: " + str(n))
    }
    return n / 2
}

fn open(p: str) -> str!Kind {
    if p == "a" {
        fail(NotFound)
    }
    fail(Denied(p))
}

fn find(xs: [int], x: int) -> int? {
    for i in 0..len(xs) {
        if xs[i] == x {
            return i
        }
    }
    return none
}

fn main() {
    let a = args()
    print("start")
    if a[0] == "half" {
        print(half(4)?)
        print(half(5)?)
    } else if a[0] == "plain" {
        print(open("a")?)
    } else if a[0] == "values" {
        print(open("b")?)
    } else if a[0] == "none" {
        print(find([1], 2)?)
    } else if a[0] == "fail" {
        fail("stop \"here\"")
    } else if a[0] == "failenum" {
        fail(Denied("x"))
    }
    print("end")
}

test "passes" {
    assert half(8)? == 4
}

test "fails with the message" {
    let n = half(3)?
    assert n == 1
}

test "fail in a test" {
    fail(NotFound)
}
FLEDGE

rt() { printf '{"ok":false,"runtime_error":{"code":"FDG1018","message":"unhandled error: `%s`","line":%s}}' "$1" "$2"; }
"$fledge" build p.fdg -o fast > /dev/null && "$fledge" build --release p.fdg -o release > /dev/null || { echo "FAIL build"; exit 1; }
for mode in run interpret build release; do
    case $mode in run) cmd=("$fledge" run p.fdg);; interpret) cmd=("$fledge" run --interpret p.fdg);; build) cmd=(./fast);; *) cmd=(./release);; esac
    # check ARG WANTED-STDOUT WANTED-STDERR
    check() {
        "${cmd[@]}" "$1" > out 2> err; local got=$?
        if [ $got != 101 ] || [ "$(cat out)" != "$2" ] || [ "$(cat err)" != "$3" ]; then
            echo "FAIL [$mode] $1: exit code $got"; cat out err; bad=1
        fi
    }
    check half "start
2" "$(rt 'odd: 5' 31)"
    check plain start "$(rt NotFound 33)"
    check values start "$(rt Denied 35)"
    check none start "$(rt none 37)"
    check fail start "$(rt 'stop \"here\"' 39)"
    check failenum start "$(rt Denied 41)"
    "${cmd[@]}" other > out 2>&1 && [ "$(cat out)" = "start
end" ] || { echo "FAIL [$mode] other"; cat out; bad=1; }
done

"$fledge" test p.fdg > out
want='{"ok":false,"passed":1,"failed":2,"tests":[{"name":"passes","ok":true},{"name":"fails with the message","ok":false,"error":{"code":"FDG1018","message":"unhandled error: `odd: 3`","line":51}},{"name":"fail in a test","ok":false,"error":{"code":"FDG1018","message":"unhandled error: `NotFound`","line":56}}]}'
[ "$(cat out)" = "$want" ] || { echo "FAIL test"; cat out; bad=1; }
"$fledge" test --interpret p.fdg > out
[ "$(cat out)" = "$want" ] || { echo "FAIL test --interpret"; cat out; bad=1; }
exit $bad
