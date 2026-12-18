#!/bin/bash
# fledge eval, fledge repl and fledge watch.
# Usage: tests/repl.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
cd "$dir" || exit 1
watcher=
trap '[ -n "$watcher" ] && kill $watcher 2>/dev/null; rm -rf "$dir"' EXIT
bad=0
same() { [ "$2" = "$3" ] || { echo "FAIL $1: got"; echo "$2"; echo "wanted"; echo "$3"; bad=1; }; }

# eval: the value of the last statement, as Fledge would write it
same "int" "$("$fledge" eval '1 + 2 * 3')" 7
same "float" "$("$fledge" eval 'sqrt(2.0)')" 1.4142135623730951
same "str" "$("$fledge" eval '"a" + "b"')" ab
same "value before an item" "$("$fledge" eval $'let x = 2\nx + 1\nfn f() -> int {\n\treturn 1\n}')" 3
same "statements" "$("$fledge" eval "$(printf 'var x = 2\nx *= 5\n// the value\nx + 1')")" 11
same "print" "$("$fledge" eval 'print("hi")')" hi
same "no value" "$("$fledge" eval 'let x = 1')" ""
same "array" "$("$fledge" eval '[[1, 2], []]')" "[[1, 2], []]"
same "map" "$("$fledge" eval '{"a": ["x"]}')" '{"a": ["x"]}'
same "struct" "$("$fledge" eval "$(printf 'struct P {\n    x: int\n    s: str\n}\nP { x: 1, s: "q" }')")" 'P { x: 1, s: "q" }'
same "enum" "$("$fledge" eval "$(printf 'enum E { A(int, [str]), B }\n[A(1, ["z"]), B]')")" '[E(...), E(...)]'
same "variant" "$("$fledge" eval "$(printf 'enum E { A(int, [str]), B }\nA(1, ["z"])')")" 'A(1, ["z"])'
same "match" "$("$fledge" eval "$(printf 'match 2 {\n    2 => "two"\n    _ => "other"\n}')")" two
same "args" "$("$fledge" eval 'args()' a b)" '["a", "b"]'
same "input" "$(echo xyz | "$fledge" eval 'trim(read_input())')" xyz
same "own main" "$("$fledge" eval "$(printf 'fn main() {\n    print(5)\n}')")" 5
same "verbatim over lines" "$("$fledge" eval "$(printf 'let n = 1\nlet s = $@"a {n}\n""b"""\ns')")" "$(printf 'a 1\n"b"')"
printf 'fn twice(x: int) -> int {\n    return x * 2\n}\n' > lib.fdg
same "use" "$("$fledge" eval "$(printf 'use lib\nlib.twice(4)')")" 8
# errors are JSON, with lines and columns of the input
same "compile error" "$("$fledge" eval "$(printf 'let x = 2\n\nx * y')")" \
    '{"ok":false,"file":"eval","errors":[{"code":"FDG0005","message":"unknown name `y`","line":3,"col":5,"end_line":3,"end_col":6,"source":"x * y"}]}'
same "fix" "$("$fledge" eval '1 + "a"')" \
    '{"ok":false,"file":"eval","errors":[{"code":"FDG0006","message":"both sides must have the same type, found int and str","line":1,"col":1,"end_line":1,"end_col":8,"source":"1 + \"a\"","fix":{"line":1,"col":1,"end_line":1,"end_col":2,"replace_with":"str(1)"}}]}'
same "syntax error" "$("$fledge" eval 'x +* 2')" \
    '{"ok":false,"file":"eval","errors":[{"code":"FDG0002","message":"expected a value, found `*`","line":1,"col":4,"end_line":1,"end_col":5,"source":"x +* 2"}]}'
"$fledge" eval 'x' > /dev/null; same "exit code of an error" $? 1
same "runtime error" "$("$fledge" eval "$(printf 'let a = [1]\nprint(0)\na[5]')" 2>&1)" \
    "$(printf '0\n{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 5 is out of range for length 1","line":3}}')"
"$fledge" eval '[1][2]' 2> /dev/null; same "exit code of a runtime error" $? 101
"$fledge" eval 'exit(3)'; same "exit" $? 3

# repl: definitions stay, output of earlier input is not repeated, errors leave nothing behind
cat > in <<'FLEDGE'
let a = [1, 2]
push(a, 3)
a
fn sq(x: int) -> int {
    return x * x
}
sq(len(a))
print("once")
let b = a[9]
b
fn sq(x: int) -> int {
    return x + 1
}
sq(1)
pop(a)
a
1 +
    2
struct P {
    x: int
}
P { x: 3 }
read_input()
use lib
lib.twice(5)
FLEDGE
same "repl" "$("$fledge" repl < in 2>&1)" "$(cat <<'OUT'
[1, 2, 3]
9
once
{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 9 is out of range for length 3","line":1}}
{"ok":false,"file":"repl","errors":[{"code":"FDG0005","message":"unknown name `b`","line":1,"col":1,"end_line":1,"end_col":2,"source":"b"}]}
2
3
[1, 2]
3
P { x: 3 }

10
OUT
)"

# the same through the interpreter
same "eval --interpret" "$("$fledge" eval --interpret "$(printf 'let a = [1]\nprint(0)\na[5]')" 2>&1)" \
    "$(printf '0\n{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 5 is out of range for length 1","line":3}}')"
same "repl --interpret" "$("$fledge" repl --interpret < in 2>&1)" "$("$fledge" repl < in 2>&1)"

# watch: runs again when the main file or a file it uses changes, also when the program has not ended
printf 'fn main() {\n    write_file("started", "")\n    while len(args()) == 0 {\n    }\n}\n' > w.fdg
"$fledge" watch w.fdg > out 2> err &
watcher=$!
wait_for() {
    for _ in $(seq 50); do [ "$(cat out)" = "$1" ] && return; sleep 0.1; done
    echo "FAIL watch: got"; cat out err; echo "wanted"; echo "$1"; bad=1
}
for _ in $(seq 50); do [ -f started ] && break; sleep 0.1; done
[ -f started ] || { echo "FAIL watch: did not start"; bad=1; }
sleep 0.2; printf 'use lib\nfn main() {\n    print(lib.twice(1))\n}\n' > w.fdg
wait_for 2
sleep 0.2; printf 'fn twice(x: int) -> int {\n    return x * 3\n}\n' > lib.fdg
wait_for "$(printf '2\n3')"
sleep 0.2; printf 'use lib\nfn main() {\n    print(lib.twice(10))\n}\n' > w.fdg
wait_for "$(printf '2\n3\n30')"
kill $watcher; wait $watcher 2>/dev/null; watcher=
same "watch report" "$(tail -1 err)" '{"watch":"run","exit":0,"files":2}'
exit $bad
