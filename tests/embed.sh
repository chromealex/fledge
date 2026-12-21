#!/bin/bash
# The C embedding API: builds examples/embed/host.c against libfledge.a and checks what it prints.
# Usage: tests/embed.sh [path to fledge]; libfledge.a is next to it.
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
root=$(cd "$(dirname "$0")/.." && pwd)
lib=$(dirname "$fledge")/libfledge.a
[ -f "$lib" ] || { echo "FAIL no $lib"; exit 1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
libs="-lm"
[ "$(uname)" = Linux ] && libs="$libs -lpthread -ldl"
case "$(uname -s)" in MINGW* | MSYS*) libs="$libs -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32" ;; esac # what Rust's std needs
cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/examples/embed/host.c" "$lib" $libs -o "$dir/host" || { echo "FAIL build"; exit 1; }
"$dir/host" > "$dir/out" 2>&1; code=$?
tr -d '\r' < "$dir/out" > "$dir/lf" && mv "$dir/lf" "$dir/out" # Windows: host.c prints in text mode, \n as \r\n
want='compile error: yes {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0006","message":"the returned value must be int, found str","at":"2:12-15","source":"return \"x\""}]}
score: 12
bonus was called 6 times
shout: HI!HI!HI! (9 bytes)
mean: 1.75
even: true
item: 20
item: 101 {"ok":false,"runtime_error":{"code":"FDG1001","message":"index 7 is out of range for length 3","at":"27"}}
deep: 1000
deep: 101 {"ok":false,"runtime_error":{"code":"FDG1009","message":"stack overflow: recursion is too deep"}}
lookup: green/6 (7 bytes)
lookup: 101 {"ok":false,"runtime_error":{"code":"FDG1018","message":"unhandled error: `no such setting`"}}
nothing: 1 {"ok":false,"errors":[{"code":"FDG0005","message":"there is no function `nothing`"}]}
shout: 1 {"ok":false,"errors":[{"code":"FDG0006","message":"value 1 of `shout` has the wrong kind"}]}
main runs only when called
main: done
item: 20'
if [ $code != 0 ] || [ "$(cat "$dir/out")" != "$want" ]; then
    echo "FAIL host: exit $code"; diff <(echo "$want") "$dir/out"; exit 1
fi

# the place of an error: the line in its file, and that file, also after a call of another program
cc -O2 -Wall -Wno-unused-parameter -I"$root/include" "$root/tests/embed/files.c" "$lib" $libs -o "$dir/files" || { echo "FAIL build files"; exit 1; }
printf '// a file before the others\nfn small(n: int) -> int {\n\tassert n<5\n\treturn n\n}\n' > "$dir/other.fdg"
(cd "$dir" && ./files 2>&1 | tr -d '\r') > "$dir/out"
want='other file: {"ok":false,"runtime_error":{"code":"FDG1008","message":"assertion failed","file":"other.fdg","at":"3","left":"7","right":"5"}}
main file: {"ok":false,"runtime_error":{"code":"FDG1001","message":"index 1 is out of range for length 1","at":"8"}}
one file: {"ok":false,"runtime_error":{"code":"FDG1001","message":"index 1 is out of range for length 1","at":"3"}}
other file, after a call from the host: {"ok":false,"runtime_error":{"code":"FDG1008","message":"assertion failed","file":"other.fdg","at":"3","left":"8","right":"5"}}'
for mode in "the interpreter" "machine code"; do echo "$mode"; echo "$want"; done > "$dir/want"
cmp -s "$dir/want" "$dir/out" || { echo "FAIL places of errors:"; diff "$dir/want" "$dir/out"; exit 1; }

# Also runs on Windows where embed_limits.sh needs unavailable POSIX APIs.
cc -O2 -Wall -Wextra -Werror -I"$root/include" "$root/tests/embed/contexts.c" "$lib" $libs -o "$dir/contexts" || exit 1
"$dir/contexts" || exit 1
FLEDGE_TREE=1 "$dir/contexts" || exit 1

# Build runtime.c into this host so the test can inspect its own thread-local state.
cc -O2 -ffp-contract=off -I"$root/include" "$root/tests/embed/worker_memory.c" "$lib" $libs -o "$dir/worker_memory" || exit 1
"$dir/worker_memory" || exit 1
FLEDGE_TREE=1 "$dir/worker_memory" || exit 1
