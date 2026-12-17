#!/bin/bash
# Release builds make calls into standard modules as cheap as in C (src/inline.rs): the C of a module is
# `static inline` in the program's C file, and libm functions are called by their own names.
# Usage: tests/module_inline.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }
cat > p.fdg <<'EOF'
use math
use random

fn main() {
    random.seed(7)
    var s: long = 0
    for i in 0..1000 {
        s += random.int(1, 6)
    }
    print(s)
    let x = 0.5
    print(math.sin(x) * math.sin(x) + math.cos(x) * math.cos(x))
    print(math.ceil(2.25) + math.trunc(-2.75) + math.round(2.5))
}
EOF
"$fledge" build --release --emit-c p.c p.fdg -o p > /dev/null || fail "build"
"$fledge" run p.fdg > want || fail "run"
./p > got && cmp -s want got || fail "release prints other values: $(cat got) / $(cat want)"
grep -q '^static inline int32_t fdg_random_int(' p.c || fail "fdg_random_int is not static inline"
grep -q '^static inline void fdg_random_shuffle(' p.c || fail "fdg_random_shuffle is not static inline"
grep -q '^#define x_sin sin$' p.c || fail "sin is not called by its name"
grep -q '^#define x_ceil ceil$' p.c || fail "ceil is not called by its name"
# an extern fn with other types than libm's keeps a name of its own
cat > q.fdg <<'EOF'
extern fn labs(x: long) -> long
extern fn pow(x: float, y: float) -> float

fn main() {
    print(labs(-3))
    print(pow(2.0, 10.0))
}
EOF
"$fledge" build --release --emit-c q.c q.fdg -o q > /dev/null || fail "build q"
[ "$(./q | tr '\n' ' ')" = "3 1024.0 " ] || fail "q prints $(./q)"
grep -q '^#define x_pow pow$' q.c || fail "pow is not called by its name"
grep -q 'x_labs(int64_t) __asm__' q.c || fail "labs lost its own name"
exit $bad
