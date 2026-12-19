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
want='{"ok":false,"passed":1,"failed":2,"tests":[{"name":"too deep","ok":false,"error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}},{"name":"too deep again","ok":false,"error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}}]}'
[ "$("$fledge" test p.fdg 2>&1)" = "$want" ] || fail "test: $("$fledge" test p.fdg 2>&1)"
"$fledge" build p.fdg -o fast > /dev/null || fail "build"
"$fledge" build --release p.fdg -o release > /dev/null || fail "build --release"
for cmd in "$fledge run p.fdg" ./fast ./release; do
    for threads in 1 4; do
        FLEDGE_THREADS=$threads $cmd > out 2> err; code=$?
        [ $code = 101 ] && [ "$(cat out)" = $'100000\n8999994' ] && [ "$(cat err)" = "$err" ] || fail "$cmd, $threads threads: $code $(head -c 300 out err)"
    done
done
# endless recursion inside `parallel { }`: every thread overflows its stack, several times; the program still ends
# with FDG1009, never with SIGILL (macOS kept the signal stack of a thread that jumped out of the handler in use)
cat > par.fdg <<'FLEDGE'
struct Tree {
    kids: [Tree]
}
fn build(depth: int) -> Tree {
    if depth == 0 {
        return Tree { kids: [] }
    }
    parallel {
        let left = build(depth - 1)
        let right = build(depth - 2)
    }
    return Tree { kids: [left, right] }
}
fn main() {
    print(len(build(1).kids))
}
FLEDGE
"$fledge" build par.fdg -o par_fast > /dev/null && "$fledge" build --release par.fdg -o par_release > /dev/null || fail "build par"
for cmd in "$fledge run par.fdg" ./par_fast ./par_release; do
    for k in 1 2 3 4 5 6 7 8 9 10 11 12; do
        $cmd > out 2> err; code=$?
        [ $code = 101 ] && grep -q '"code":"FDG1009"' err || { fail "$cmd, parallel recursion: exit $code $(head -c 200 err)"; break; }
    done
done
# the same for writes into frozen values, which also come as a signal: caught again and again, mixed with overflows
{
    echo 'fn forever(n: int) -> int { return forever(n + 1) + forever(n + 2) }'
    for k in 1 2 3 4; do
        printf 'test "frozen %s" {\n    let xs = freeze(range(0, 10000))\n    xs[5] = 1\n}\ntest "deep %s" {\n    assert forever(0) == 1\n}\n' $k $k
    done
} > frozen.fdg
"$fledge" test frozen.fdg > out 2>&1
[ "$(grep -o FDG1029 out | wc -l | tr -d ' ') $(grep -o FDG1009 out | wc -l | tr -d ' ')" = "4 4" ] || fail "frozen values and overflows: $(head -c 600 out)"
# the handlers themselves have no undefined behaviour (the context that they get is less aligned than its type), and
# jumping out with _longjmp also works when it is the one of ASan, which uses the stack
if [ "$(uname)" = Darwin ]; then
    "$fledge" build --release --emit-c par.c par.fdg -o par_release > /dev/null &&
        clang -O1 -g -w -fwrapv -fsanitize=address,undefined -fno-sanitize-recover=all par.c -o par_san -lm -pthread || fail "build with sanitizers"
    for k in 1 2 3; do
        ASAN_OPTIONS=detect_leaks=0:use_sigaltstack=0:detect_stack_use_after_return=0 ./par_san > out 2> err; code=$?
        [ $code = 101 ] && grep -q '"code":"FDG1009"' err || { fail "sanitizers, parallel recursion: exit $code $(head -c 300 err)"; break; }
    done
else
    echo "SKIP sanitizers on the signal handlers: macOS only"
fi
exit $bad
