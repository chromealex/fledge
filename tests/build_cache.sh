#!/bin/bash
# Release builds keep object files in a cache: a second build compiles nothing, a changed file is compiled
# again, and runtime errors still name the right file and line when other files have changed.
# Usage: tests/build_cache.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
export FLEDGE_CACHE="$dir/cache"
cd "$dir" || exit 1

cat > main.fdg <<'EOF'
use lib

fn _helper() -> int {
    return 10
}

fn main() {
    print(_helper() + lib.value())
    if len(args()) > 0 {
        print(lib.crash(3))
    }
}
EOF
cat > lib.fdg <<'EOF'
fn _helper() -> int {
    return 1
}

fn value() -> int {
    return _helper()
}

fn crash(i: int) -> int {
    let a = [1, 2, 3]
    return a[i]
}
EOF

build() { "$fledge" build --release --time main.fdg -o prog 2> time.txt > log.txt || { fail "build: $(cat log.txt)"; return 1; }; }
crash() { # line of the error in lib.fdg
    ./prog x 2> err.txt > /dev/null
    grep -q "\"file\":\"lib.fdg\",\"at\":\"$1\"}" err.txt || fail "crash at line $1: $(cat err.txt)"
}

build && [ "$(./prog)" = 11 ] || fail "first build: $(./prog)"
ls "$FLEDGE_CACHE"/*.o > /dev/null 2>&1 || fail "no object files in the cache"
crash 11
build && grep -q "compile: .* 0 of" time.txt || fail "second build compiled again: $(cat time.txt)"
[ "$(./prog)" = 11 ] || fail "second build"

sed -i.bak 's/return 1$/return 2/' lib.fdg
build && [ "$(./prog)" = 12 ] || fail "changed lib: $(./prog)"
printf '// one\n// two\n' | cat - main.fdg > m && mv m main.fdg
build && [ "$(./prog)" = 12 ] || fail "lines added to main"
crash 11
printf '// one\n' | cat - lib.fdg > m && mv m lib.fdg
build && crash 12

# With clang the runtime that the units share is a precompiled header in the cache. A broken one (as after a
# change of the system's headers) is made again, and the build still works.
want=12
if ls "$FLEDGE_CACHE"/*.pch > /dev/null 2>&1; then
    for p in "$FLEDGE_CACHE"/*.pch; do echo broken > "$p"; done
    sed -i.bak 's/return 2$/return 3/' lib.fdg
    build && [ "$(./prog)" = 13 ] || fail "broken precompiled header: $(cat log.txt)"
    sed -i.bak 's/return 3$/return 4/' lib.fdg
    build && [ "$(./prog)" = 14 ] || fail "after a broken precompiled header"
    grep -q broken "$FLEDGE_CACHE"/*.pch && fail "the broken precompiled header stayed"
    want=14
fi

# Cleaning: with more than 2000 files old ones go, but none used in the last ten minutes: another build that runs at
# the same time may still have to link it.
(cd "$FLEDGE_CACHE" && touch new{1..1600}.o && touch -t 202001010000 old{1..700}.o)
sed -i.bak 's/^use lib$/use lib \/\/ cleaned/' main.fdg
build || fail "a build that cleans the cache"
[ "$(ls "$FLEDGE_CACHE" | grep -c '^new')" = 1600 ] || fail "cleaning removed files that were just used"
[ "$(ls "$FLEDGE_CACHE" | grep -c '^old')" -lt 700 ] || fail "cleaning removed no old files"

# Many builds at the same time, each with units of its own and the shared ones: from an empty cache, from a full one,
# and while every build cleans a cache in which all that they need is old.
mkdir par
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
    mkdir "par/$i"
    cp lib.fdg "par/$i/"
    { cat main.fdg; echo "fn own() -> int { return $i }"; } | sed 's/print(_helper() + lib.value())/print(_helper() + lib.value() + own() * 1000)/' > "par/$i/main.fdg"
done
at_once() { # $1: what for
    for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
        # not all at the same step: one ends and cleans while others compile and link
        (cd "par/$i" && rm -f prog && sleep "$((i / 5)).$((i * 2 % 10))" && "$fledge" build --release main.fdg -o prog > log.txt 2>&1 && ./prog > out.txt 2>&1) &
    done
    wait
    for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
        [ "$(cat "par/$i/out.txt")" = $((i * 1000 + want)) ] || { fail "12 builds at once, $1: build $i: $(head -c 400 "par/$i/log.txt")"; return; }
        rm -f "par/$i/out.txt"
    done
}
export FLEDGE_CACHE="$dir/cache2"
at_once "empty cache"
at_once "full cache"
for k in 1 2 3 4 5; do
    # files of other builds that are newer than all these builds will use, as on a busy machine
    (cd "$FLEDGE_CACHE" && touch old{1..2600}.o && find . -name '*.o' -exec touch -t 202001010000 {} + && touch -t 209901010000 busy{1..1600}.o)
    at_once "cleaning, round $k"
    [ "$(ls "$FLEDGE_CACHE" | grep -c '^old')" -lt 2600 ] || fail "12 builds at once cleaned nothing"
done
export FLEDGE_CACHE="$dir/cache"

FLEDGE_CACHE=off build && [ "$(./prog)" = $want ] || fail "without a cache"

# Started by an Intel program on Apple silicon (a shell or terminal under Rosetta), clang makes x86-64 code by itself:
# builds must still get the architecture of fledge, and the cache no objects of the other one.
if [ "$(uname -s)" = Darwin ] && /usr/bin/arch -x86_64 /usr/bin/true 2> /dev/null && /usr/bin/arch -arm64 /usr/bin/true 2> /dev/null; then
    export FLEDGE_CACHE="$dir/intel"
    under() { /usr/bin/arch -x86_64 /bin/bash -c '"$@"' - "$fledge" "$@" > log.txt 2>&1; }
    want=$("$fledge" run main.fdg)
    for how in "" --release "--release -g" "--release --shared-runtime"; do
        rm -f prog
        under build $how main.fdg -o prog && [ "$(./prog)" = "$want" ] || fail "build $how under Rosetta: $(head -c 500 log.txt)"
        "$fledge" build $how main.fdg -o prog > log.txt 2>&1 && [ "$(./prog)" = "$want" ] || fail "build $how after one under Rosetta: $(head -c 500 log.txt)"
    done
else
    echo "SKIP builds started by an Intel program: only on Apple silicon with Rosetta"
fi
exit $bad
