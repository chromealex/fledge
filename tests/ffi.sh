#!/bin/bash
# extern fn and link: a C file of the program in all modes, standard modules, and the errors.
# Usage: tests/ffi.sh [path to fledge]
here=$(realpath "$(dirname "$0")")
fledge=$(realpath "${1:-$here/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
bad=0
fail() { echo "FAIL $*"; bad=1; }

cd "$here/ffi" || exit 1
want_err='{"ok":false,"runtime_error":{"code":"FDG1017","message":"40000 does not fit in i16","at":"44"}}'
for mode in "" --interpret; do
    "$fledge" run $mode main.fdg > "$dir/out" 2> "$dir/err"
    [ $? = 101 ] && cmp -s "$dir/out" want.txt && [ "$(cat "$dir/err")" = "$want_err" ] || { fail "run $mode ffi"; cat "$dir/out" "$dir/err"; }
done
for mode in "" --release; do
    "$fledge" build $mode main.fdg -o "$dir/ffi" > "$dir/log" || { fail "build $mode ffi: $(cat "$dir/log")"; continue; }
    "$dir/ffi" > "$dir/out" 2> "$dir/err"
    [ $? = 101 ] && cmp -s "$dir/out" want.txt && [ "$(cat "$dir/err")" = "$want_err" ] || { fail "build $mode ffi"; cat "$dir/out" "$dir/err"; }
done
# C calls Fledge function values given for `fn(...)` parameters
"$fledge" run callback/main.fdg > "$dir/out" 2>&1 && cmp -s "$dir/out" callback/want.txt || { fail "run callback"; cat "$dir/out"; }
for mode in "" --release; do
    "$fledge" build $mode callback/main.fdg -o "$dir/cb" > "$dir/log" && "$dir/cb" > "$dir/out" 2>&1 && cmp -s "$dir/out" callback/want.txt || { fail "build $mode callback"; cat "$dir/log" "$dir/out"; }
done
# a text for C ends in a zero byte unless the next parameter is its length
for mode in "" --interpret; do
    "$fledge" run $mode text_end/main.fdg > "$dir/out" 2>&1 && cmp -s "$dir/out" text_end/want.txt || { fail "run $mode text_end"; cat "$dir/out"; }
done
for mode in "" --release; do
    "$fledge" build $mode text_end/main.fdg -o "$dir/te" > "$dir/log" && "$dir/te" > "$dir/out" 2>&1 && cmp -s "$dir/out" text_end/want.txt || { fail "build $mode text_end"; cat "$dir/log" "$dir/out"; }
done
# a file of the program comes before the standard module of that name
[ "$("$fledge" run shadow/main.fdg)" = 7 ] && [ "$("$fledge" run --interpret shadow/main.fdg)" = 7 ] || fail "shadow"
"$fledge" spec c | grep -q '^# c: calling C' || fail "spec c"
"$fledge" spec nope | grep -qE '"there is no page `nope`;.* modules: (.*, )?c(,|;)' || fail "spec nope"

# errors
cd "$dir" || exit 1
err() { # file text, command, expected part of the output
    printf '%b' "$1" > e.fdg
    "$fledge" $2 e.fdg > out 2>&1
    grep -qF "$3" out || { fail "$2 $1: $(cat out)"; }
}
err 'extern fn nosuch(x: int) -> int\nfn main() { print(nosuch(1)) }\n' run '"code":"FDG0009","message":"C function `nosuch` of `extern fn nosuch` was not found'
err 'extern fn nosuch(x: int) -> int\nfn main() { print(nosuch(1)) }\n' 'run --interpret' '"code":"FDG0009","message":"C function `nosuch` of `extern fn nosuch` was not found'
err 'link "nosuchlib"\nfn main() { print(1) }\n' run '"code":"FDG0009","message":"C library `nosuchlib`'
err 'link "nosuchlib"\nfn main() { print(1) }\n' 'run --interpret' '"code":"FDG0009","message":"C library `nosuchlib`'
err 'link "nosuchlib"\nfn main() { print(1) }\n' build '"code":"FDG0009","message":"C library `nosuchlib`'
err 'link "no.c"\nfn main() {}\n' check '"code":"FDG0009","message":"there is no C file'
err 'link "-lz"\nfn main() {}\n' check '"code":"FDG0009","message":"`-lz` is no library name'
err 'extern fn f(x: {str: int}) -> [int]\nfn main() {}\n' check 'C takes numbers, bool, str, ptr, function values, and arrays of numbers or ptr, not {str: int}'
err 'extern fn f(x: [str])\nfn main() {}\n' check 'not [str]'
err 'extern fn f() -> [int]\nfn main() {}\n' check 'an `extern fn` returns a number, bool, str or ptr, not [int]'
err 'extern fn tn_alloc(n: long) -> ptr\nfn main() {}\n' check 'the C name `tn_alloc` belongs to the Fledge runtime'
err 'extern fn a(s: str) -> long = "strlen"\nextern fn b(s: str) -> int = "strlen"\nfn main() {}\n' check 'C function `strlen` is declared elsewhere with other types'
err 'extern fn f(x: int) -> int {\n    return x\n}\nfn main() {}\n' check 'an `extern fn` has no body'
err 'fn main() { print(c.is_null(c.null())) }\n' check '"replace_with":"use c\n"'
err 'extern fn toupper(ch: u8) -> u8\nfn main() { print(toupper(300)) }\n' run '"message":"300 does not fit in u8","at":"2"'
err 'extern fn f(g: fn(int) -> int)\nfn h(x: long) -> long {\n    return x\n}\nfn main() { f(h) }\n' check 'argument 1 of `f` must be fn(int) -> int, found fn(long) -> long'
err 'extern fn f(g: fn(int))\nfn main() { f(3) }\n' check 'argument 1 of `f` must be fn(int), found int'
err 'extern fn f() -> fn(int)\nfn main() {}\n' check 'an `extern fn` returns a number, bool, str or ptr, not fn(int)'
# signal, not atexit: glibc keeps atexit out of libc.so, so dlsym does not find it
err 'extern fn signal(sig: int, f: fn(int)) -> long\nfn main() { print(signal(15, x => print(x))) }\n' 'run --interpret' 'cannot give a function value to C'
err 'extern fn toupper(ch: u8) -> u8\nfn main() { print(toupper(300)) }\n' 'run --interpret' '"message":"300 does not fit in u8","at":"2"'
printf 'extern "C" fn strlen(s: str) -> long\nfn main() { print(strlen("ab")) }\n' > e.fdg
"$fledge" fix e.fdg > /dev/null && [ "$(head -1 e.fdg)" = 'extern fn strlen(s: str) -> long' ] && [ "$("$fledge" run e.fdg)" = 2 ] || fail 'extern "C"'
err 'extern fn f() -> ptr = "fdg_c_null"\nfn main() { print(f()) }\n' check '`print` takes int, f64, bool or str, found ptr'
printf 'link "z"\n// gives the version\nextern fn zlibVersion() -> str\nextern fn _hidden() -> int\nfn main() {}\n' > e.fdg
[ "$("$fledge" outline e.fdg)" = "$(printf 'link "z"\n// gives the version\nextern fn zlibVersion() -> str\nextern fn _hidden() -> int\nfn main()')" ] || fail "outline: $("$fledge" outline e.fdg)"
# fix never writes a standard module, and builds never call it an output
printf 'use c\nfn main() { let x = 1; print(c.is_null(c.null())) }\n' > e.fdg
"$fledge" fix e.fdg > out && [ ! -e '<std>' ] && [ "$("$fledge" run e.fdg)" = true ] || fail "fix with std: $(cat out)"
"$fledge" build e.fdg -o c > out && [ "$(./c)" = true ] || fail "build -o c: $(cat out)"
exit $bad
