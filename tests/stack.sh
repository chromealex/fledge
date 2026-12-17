#!/bin/bash
# Deep recursion works (8 MB of stack on every system), too deep recursion is FDG1009 in all modes and in tests,
# also twice in a row, and output printed before it is kept. Also runs a parallel loop on several threads.
# Usage: tests/stack.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

cat > p.fdg <<'FLEDGE'
fn depth(n: int) -> int {
    if n == 0 {
        return 0
    }
    return depth(n - 1) + 1
}
// two calls, so that no compiler turns it into a loop
fn forever(n: int) -> int {
    return forever(n + 1) + forever(n + 2)
}
test "deep but fine" {
    assert depth(100000) == 100000
}
test "too deep" {
    assert forever(0) == 1
}
test "too deep again" {
    assert forever(0) == 1
}
fn main() {
    print(depth(100000))
    print(sum(map(range(0, 3000000), x => long(x) % 7)))
    print(forever(0))
}
FLEDGE
err='{"ok":false,"runtime_error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}}'
want='{"ok":false,"passed":1,"failed":2,"tests":[{"name":"deep but fine","ok":true},{"name":"too deep","ok":false,"error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}},{"name":"too deep again","ok":false,"error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}}]}'
[ "$("$fledge" test p.fdg 2>&1)" = "$want" ] || fail "test: $("$fledge" test p.fdg 2>&1)"
"$fledge" build p.fdg -o fast > /dev/null || fail "build"
"$fledge" build --release p.fdg -o release > /dev/null || fail "build --release"
for cmd in "$fledge run p.fdg" ./fast ./release; do
    for threads in 1 4; do
        FLEDGE_THREADS=$threads $cmd > out 2> err; code=$?
        [ $code = 101 ] && [ "$(cat out)" = $'100000\n8999994' ] && [ "$(cat err)" = "$err" ] || fail "$cmd, $threads threads: $code $(head -c 300 out err)"
    done
done
exit $bad
