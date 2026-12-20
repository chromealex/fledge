#!/bin/bash
# Errors of the standard modules fixed, random, encoding, time and unicode, in every mode.
# Usage: tests/std_errors.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
fail() { echo "FAIL $*"; bad=1; }

# runtime PROGRAM TEXT: run, run --interpret, build and build --release stop with exit code 101 and TEXT in the error
runtime() {
    printf '%s\n' "$1" > a.fdg
    "$fledge" build a.fdg -o fast > /dev/null && "$fledge" build --release a.fdg -o release > /dev/null || { fail "build: $1"; return; }
    for cmd in "$fledge run a.fdg" "$fledge run --interpret a.fdg" ./fast ./release; do
        $cmd > out 2> err; local code=$?
        [ $code = 101 ] && grep -qF -- "$2" err || { fail "$cmd: $1: exit code $code"; cat err; }
    done
}
# compile PROGRAM TEXT: check reports TEXT
compile() {
    printf '%s\n' "$1" > a.fdg
    "$fledge" check a.fdg > out && fail "accepted: $1"
    grep -qF -- "$2" out || { fail "$1"; cat out; }
}

runtime $'use fixed\nfn main() {\n    print(fixed.ratio16(1, 0).raw)\n}' '"code":"FDG1002"'
runtime $'use fixed\nfn main() {\n    print((fixed.q32(1)/fixed.q32(0)).raw)\n}' '"code":"FDG1002"'
runtime $'use random\nfn main() {\n    print(random.int(3, 1))\n}' '"code":"FDG1008","message":"assertion failed","file":"<std>/random.fdg"'
runtime $'use random\nfn main() {\n    let e: [str] = []\n    print(random.pick(e))\n}' '"code":"FDG1001","message":"index -1 is out of range for length 0","at":"4"'
compile $'use random\nfn f() -> [int] {\n    return [1]\n}\nfn main() {\n    print(random.pick(f()))\n}' 'so it takes a name'
compile $'use random\nfn main() {\n    random.shuffle("abc")\n}' '`random.shuffle` needs an array, found str'
compile $'use random\nfn main() {\n    random.shuffle([1], [2])\n}' 'FDG0006'
runtime $'use unicode\nfn main() {\n    print(unicode.char(0xD800))\n}' '"code":"FDG1007"'
runtime $'use encoding\nfn main() {\n    print(encoding.from_u32_le("abc", 0))\n}' '"code":"FDG1001"'
runtime $'use encoding\nfn main() {\n    let b: [u8] = array(6, 0)\n    encoding.put_le(b, 3, u64(1), 4)\n}' '"code":"FDG1001"'
runtime $'use encoding\nfn main() {\n    print(encoding.from_u32_le("abcd", -1))\n}' '"code":"FDG1001"'
runtime $'use time\nfn main() {\n    print(time.parse("x", "%Y")?)\n}' '"code":"FDG1018","message":"unhandled error: `text does not match the format at position 0'
[ $bad = 0 ] && echo "std module errors passed"
exit $bad
