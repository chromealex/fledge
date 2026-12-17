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
want='compile error: yes {"ok":false,"file":"embedded.fdg","errors":[{"code":"FDG0006","message":"the returned value must be int, found str","line":2,"col":12,"end_line":2,"end_col":15,"source":"return \"x\""}]}
score: 12
bonus was called 6 times
shout: HI!HI!HI! (9 bytes)
mean: 1.75
even: true
item: 20
item: 101 {"ok":false,"runtime_error":{"code":"FDG1001","message":"index 7 is out of range for length 3","line":27}}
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
