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

FLEDGE_CACHE=off build && [ "$(./prog)" = 12 ] || fail "without a cache"
exit $bad
