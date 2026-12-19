#!/bin/bash
# Deep recursion inside a host is an error of the call (FDG1009), not a crash of the host: libraries of
# `build --lib` (tests/export/deep.c, spec/export.md "Stack") and embedded programs (tests/embed/deep.c), on the main
# thread, on small stacks, on many threads, on fibers and through callbacks. The C of programs has no such check.
# Usage: tests/lib_stack.sh [path to fledge] [--tsan]; libfledge.a is next to it. --tsan: only the library, and its threads
# under ThreadSanitizer: no data race may be reported.
root=$(cd "$(dirname "$0")/.." && pwd)
fledge=$(realpath "${1:-$root/target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }
win=; case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) win=1 ;; esac
cc=${CC:-cc}
flags="-O1 -Wall -Wextra -Wno-deprecated-declarations"
cp "$root/tests/export/deep.fdg" "$dir/"
if [ "${2:-}" = --tsan ]; then
    "$fledge" build --release --lib static --emit-c "$dir/deep.c" "$dir/deep.fdg" -o "$dir/libdeep.a" > "$dir/log" 2>&1 || fail "build --lib: $(head -c 600 "$dir/log")"
    # rooms(): how many places of the table of stacks are in use
    printf '%s\n' '#include "deep.c"' 'unsigned rooms(void) { unsigned n = 0; for (int i = 0; i < 65536; i++) n += tn_low_rooms[i] != 0; return n; }' > "$dir/rooms.c"
    clang -O1 -g -w -fsanitize=thread -DROOMS -I"$dir" "$root/tests/export/deep.c" "$dir/rooms.c" -lm -lpthread -o "$dir/host" > "$dir/log" 2>&1 || fail "tsan build: $(head -c 800 "$dir/log")"
    TSAN_OPTIONS=halt_on_error=1 "$dir/host" --tsan > "$dir/out" 2>&1; st=$?
    [ $st = 0 ] && grep -q '^ok' "$dir/out" || fail "tsan: exit $st: $(grep -m3 -A14 'WARNING\|FAIL' "$dir/out" | head -c 2500)"
    [ $bad = 0 ] && echo "lib_stack --tsan: ok"
    exit $bad
fi
for kind in --release "" --asan; do
    [ "$kind" = --asan ] && [ -n "$win" ] && { echo "SKIP lib_stack --asan: the C compiler of Windows has no AddressSanitizer"; continue; }
    "$fledge" build $kind --lib static "$dir/deep.fdg" -o "$dir/libdeep.a" > "$dir/log" 2>&1 || { fail "build $kind --lib: $(head -c 600 "$dir/log")"; continue; }
    link=$(python3 -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["link"]))' "$dir/log")
    # shellcheck disable=SC2086
    $cc $flags -I"$dir" "$root/tests/export/deep.c" "$dir/libdeep.a" $link -pthread ${win:+-lpsapi} -o "$dir/host" > "$dir/log" 2>&1 || { fail "the host of $kind does not build: $(head -c 800 "$dir/log")"; continue; }
    "$dir/host" ${kind:+"$kind"} > "$dir/out" 2> "$dir/err"; st=$?
    [ $st = 0 ] && grep -q '^ok' "$dir/out" || fail "library $kind: exit $st: $(head -8 "$dir/out" | cut -c1-200 | tr '\n' '|') $(grep -v FDG1009 "$dir/err" | head -c 600)"
done
# a program has the handler, and no check
printf '%s\n' 'fn down(n: int) -> int {' '	if n == 0 {' '		return 0' '	}' '	return down(n-1) + 1' '}' 'fn main() {' '	print(down(5))' '}' > "$dir/p.fdg"
"$fledge" build --release --emit-c "$dir/p.c" "$dir/p.fdg" -o "$dir/p" > /dev/null 2>&1
[ "$(grep -c '^TN_LOW();' "$dir/p.c")" = 0 ] || fail "the C of a program has checks of the stack"
lib=$(dirname "$fledge")/libfledge.a
libs="-lm -lpthread"
[ "$(uname)" = Linux ] && libs="$libs -ldl"
[ -n "$win" ] && libs="-lm -lws2_32 -luserenv -lntdll -lbcrypt -lsynchronization -ladvapi32 -lshell32"
# shellcheck disable=SC2086
if $cc $flags -I"$root/include" "$root/tests/embed/deep.c" "$lib" $libs -o "$dir/embed" > "$dir/log" 2>&1; then
    for jit in 0 1; do
        "$dir/embed" $jit > "$dir/out" 2>&1; st=$?
        [ $st = 0 ] || fail "embedded (machine code: $jit): exit $st: $(head -8 "$dir/out" | cut -c1-200 | tr '\n' '|')"
    done
else
    fail "the host of libfledge does not build: $(head -c 800 "$dir/log")"
fi
[ $bad = 0 ] && echo "lib_stack: ok"
exit $bad
