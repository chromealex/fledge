#!/bin/bash
# Builds host.c against libfledge: bash examples/embed/build.sh [OUT]
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
libs="-lm"
[ "$(uname)" = Linux ] && libs="$libs -lpthread -ldl"
cc -O2 -I"$root/include" "$root/examples/embed/host.c" "$root/target/release/libfledge.a" $libs -o "${1:-host}"
