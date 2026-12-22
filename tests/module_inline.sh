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
    // fledge run and fledge build inline these (clif.rs)
    var c = 0.0
    for i in 0..10 {
        c += math.clamp(f64(i), 2.0, 7.5)
    }
    print(c)
    print(math.is_nan(c) || math.is_nan(math.NAN))
}
EOF
"$fledge" build --release --emit-c p.c p.fdg -o p > /dev/null || fail "build"
"$fledge" run p.fdg > want || fail "run"
./p > got && cmp -s want got || fail "release prints other values: $(cat got) / $(cat want)"
"$fledge" build p.fdg -o pf > /dev/null && ./pf > gotf && cmp -s want gotf || fail "fledge build prints other values"
grep -qx "46.0" want || fail "clamp: $(cat want)"
grep -q '^static inline int32_t fdg_random_int(' p.c || fail "fdg_random_int is not static inline"
grep -q '^static inline void fdg_random_shuffle(' p.c || fail "fdg_random_shuffle is not static inline"
# not sin and cos: clang would join them into one sincos call, whose last bit differs on macOS (inline.rs)
grep -q '^#define x_sin sin$' p.c && fail "sin is called by its name"
grep -q '^#define x_ceil ceil$' p.c || fail "ceil is not called by its name"
# units of several files share one generator: the copies of std/random.c in each keep their state in one place
printf 'use random\n\nfn roll() -> int {\n    return random.int(1, 6) * 10 + int(random.bits() %% u64(7)) + filler_1(0) * 0\n}\n' > dice.fdg
# large enough to be units of their own (see group in cgen.rs); each calls the next, as a build keeps only what main reaches
filler() { for i in $(seq 199); do printf 'fn filler_%d(x: int) -> int {\n    return x * %d + filler_%d(x - 1)\n}\n' "$i" "$i" "$((i + 1))"; done; printf 'fn filler_200(x: int) -> int {\n    return x\n}\n'; }
filler >> dice.fdg
cat > two.fdg <<'EOF'
use random
use dice

fn main() {
    random.seed(11)
    var s = ""
    for i in 0..6 {
        s += str(dice.roll()) + " " + str(random.int(1, 100)) + " "
    }
    s += str(filler_1(3)) + " "
    let a = [1, 2, 3, 4, 5, 6, 7, 8]
    random.shuffle(a)
    for i in 0..len(a) {
        s += str(a[i])
    }
    print(s)
}
EOF
filler >> two.fdg
"$fledge" build --release --time two.fdg -o two 2>&1 >/dev/null | grep -qE "of ([3-9]|[1-9][0-9]+) units" || fail "two.fdg is not in several units"
"$fledge" build --release two.fdg -o two > /dev/null || fail "build two"
"$fledge" run two.fdg > want2 || fail "run two"
./two > got2 && cmp -s want2 got2 || fail "units do not share the generator: $(cat got2) / $(cat want2)"
# fledge run and fledge build step the generator in their own code (clif.rs): the same numbers in every mode
cat > seq.fdg <<'EOF'
use random

fn main() {
    random.seed(3)
    var s = ""
    for i in 0..50 {
        s += str(random.int(-5, 1000000)) + " " + str(random.bits() % u64(1000)) + " " + str(int(random.f64() * 1000.0)) + " "
    }
    s += str(random.int(-2147483648, 2147483647))
    print(s)
}
test "unseeded numbers differ" {
    assert random.bits() != random.bits()
}
EOF
"$fledge" run seq.fdg > s1
"$fledge" build seq.fdg -o seq1 > /dev/null && ./seq1 > s2
"$fledge" build --release seq.fdg -o seq2 > /dev/null && ./seq2 > s3
"$fledge" run --interpret seq.fdg > s4
cmp -s s1 s2 && cmp -s s1 s3 && cmp -s s1 s4 || fail "random sequences differ between modes"
"$fledge" test seq.fdg | grep -q '"failed":0' || fail "unseeded generator"
# an extern fn with other types than libm's keeps a name of its own
cat > q.fdg <<'EOF'
extern fn labs(x: long) -> long
extern fn pow(x: f64, y: f64) -> f64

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
