#!/bin/bash
# Checks that `fledge fix` repairs habits from other languages, and messages that must not have a fix.
# Usage: tests/fix.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
prog() {
    printf 'struct P {\n    n: int\n    s: str\n}\nfn twice(x: int) -> int {\n    return x * 2\n}\nfn name(p: P) -> str {\n    return p.s\n}\nfn use(a: [int], s: str, w: [str], m: {str: int}, p: P, ps: [P], x: float) {\n    %s\n}\nfn main() {\n}\n' "$1"
}
# fixed BEFORE AFTER: the fixes turn one statement into the other, without errors left
fixed() {
    prog "$1" > a.fledge; prog "$2" > b.fledge
    "$fledge" fix a.fledge > out || { echo "FAIL not fixed: $1"; cat out; bad=1; return; }
    cmp -s a.fledge b.fledge || { echo "FAIL $1"; diff a.fledge b.fledge; bad=1; }
}
# wrong STATEMENT CODE TEXT: one error with this code and text, and no fix
wrong() {
    prog "$1" > a.fledge
    "$fledge" check a.fledge > out && { echo "FAIL accepted: $1"; bad=1; }
    grep -q "\"code\":\"$2\"" out && grep -qF -- "$3" out && ! grep -q '"fix"' out || { echo "FAIL $1"; cat out; bad=1; }
}
fixed 'let b = map(a, |x| x + 1)' 'let b = map(a, x => x + 1)'
fixed 'let b = map(a, |&x| x + 1)' 'let b = map(a, x => x + 1)'
fixed 'let b = map(a, |x: int| x + 1)' 'let b = map(a, x => x + 1)'
fixed 'sort_by(a, |x, y| x > y)' 'sort_by(a, (x, y) => x > y)'
fixed 'let b = map(a, lambda x: x + 1)' 'let b = map(a, x => x + 1)'
fixed 'let b = map(lambda x: x + 1, a)' 'let b = map(a, x => x + 1)'
fixed 'sort_by(a, lambda x, y: x > y)' 'sort_by(a, (x, y) => x > y)'
fixed 'let b = map(a, x -> x + 1)' 'let b = map(a, x => x + 1)'
fixed 'sort_by(a, (x: int, y: int) => x > y)' 'sort_by(a, (x, y) => x > y)'
fixed 'let b = map(a, x => { return x + 1; })' 'let b = map(a, x =>  x + 1 )'
fixed 'let b = map(a, str)' 'let b = map(a, x => str(x))'
fixed 'let b = map(a, twise)' 'let b = map(a, twice)'
fixed 'let t = s.trim()' 'let t = trim(s)'
fixed 'let n = a.len()' 'let n = len(a)'
fixed 'a.push(3)' 'push(a, 3)'
fixed 'a.append(3)' 'push(a, 3)'
fixed 'let n = p.s.trim().toUpperCase().length()' 'let n = len(upper(trim(p.s)))'
fixed 'let n = -a.len() + (s + s).len()' 'let n = -len(a) + len(s + s)'
fixed 'let t = ", ".join(w)' 'let t = join(w, ", ")'
fixed 'let t = w.join(", ")' 'let t = join(w, ", ")'
fixed 'let t = s.startsWith("a") || s.includes("b") || m.contains_key("c")' 'let t = starts_with(s, "a") || contains(s, "b") || has(m, "c")'
fixed 'let t = m.contains("c") || contains(m, "d")' 'let t = has(m, "c") || has(m, "d")'
fixed 'let b = a.filter(|x| x > 1).map(|x| x * 2)' 'let b = map(filter(a, x => x > 1), x => x * 2)'
fixed 'let t = ps[0].name()' 'let t = name(ps[0])'
fixed 'let t = s.strip() + 5.to_string()' 'let t = trim(s) + str(5)'
fixed 'for i in range(3) { a.push(i) }' 'for i in range(0, 3) { push(a, i) }'
fixed 'let t = x.max(1.0).floor()' 'let t = floor(max(x, 1.0))'
fixed 'let t = strip(s)' 'let t = trim(s)'
wrong 's.push("a")' E005 'there are no methods; call a function: push(value, ...)'
wrong 'a.insert(0, 1)' E005 'there are no methods; call a function: insert(value, ...)'
wrong 'm.push(1)' E005 'there are no methods'
wrong 'let f = x => x + 1' E006 'an inline function can be written only as'
wrong 'twice(x => x)' E006 'an inline function can be written only as'
wrong 'let b = filter(a, x => x + 1)' E006 '`filter` needs a function that gives bool, found int'
wrong 'let b = map(a, (x, y) => x)' E006 '`map` needs a function with 1 parameter(s), got 2'
wrong 'let b = map(a, name)' E006 '`map` needs a function of (int) here, but `name` takes (P)'
wrong 'let b = map(a, x => push(a, x))' E006 'this call returns nothing'
wrong 'let b = map(a, 5)' E006 '`map` needs a function here: x => value, or the name of one'
wrong 'sort_by(ps, p => p)' E006 '`sort_by` needs x => key, where the key is int, float or str; this function gives P'
wrong 'sort_by(a, (x, y) => x)' E006 '`sort_by` needs (a, b) => bool'
wrong 'let b = map(a, x => y)' E005 'unknown name `y`'
wrong 'let b = map(a, x => x) + x2' E005 'unknown name `x2`'
wrong 'let b = map(s, c => c)' E006 '`map` needs an array, found str'
wrong 'let b = sum(w)' E006 '`sum` takes [int] or [float], found [str]'
wrong 'let b = sum(w, t => t)' E006 '`sum` adds int or float values, found str'
wrong 'let b = min(a, 1, 2)' E006 '`min` takes 1 or 2 argument(s), got 3'
wrong 'let b = unique(ps)' E006 '`unique` takes [int] or [str], found [P]'
wrong 'let b = contains(ps, p)' E006 'use any(items, x => ...)'
wrong 'let b = copy(p)' E006 '`copy` takes an array or a map, found P'
wrong 'let b = map(a, x => { let y = x })' E002 'expected a value'

# runtime errors are the same in all modes
panics() {
    printf 'fn main() {\n    let e: [int] = []\n    let f: [float] = []\n    %s\n}\nfn spin(n: int) -> int {\n    var k = n\n    while k > 0 || n > 30000 {\n        k -= 1\n    }\n    return 0\n}\n' "$1" > r.fledge
    local want="{\"ok\":false,\"runtime_error\":{\"code\":\"$2\",\"message\":\"$3\",\"line\":4}}"
    "$fledge" build r.fledge -o fast > /dev/null; "$fledge" build --release r.fledge -o release > /dev/null
    for c in "$fledge run r.fledge" ./fast ./release; do
        got=$($c 2>&1); [ $? = 101 ] && [ "$got" = "$want" ] || { echo "FAIL $c: $1: $got"; bad=1; }
    done
}
panics 'print(min(e))' R013 'min or max of an empty array'
panics 'print(max(f))' R013 'min or max of an empty array'
panics 'print(replace("a", "", "b"))' R012 'replace needs a text to look for that is not empty'
panics 'print(len(range(-9223372036854775807, 9223372036854775807)))' R005 'array size 9223372036854775807 is negative or too large'
panics 'print(sum([2, 1, 0], x => 4 / x))' R002 'division by zero'
panics 'print(len(map([0, 5], x => [1, 2][x])))' R001 'index 5 is out of range for length 2'
# also when a later item fails first on another thread, or never ends
panics 'print(sum(range(0, 3000000), i => 10 / (i - 2999999) + 10 / (i - 1500000)))' R002 'division by zero'
panics 'print(len(map(range(0, 3000000), i => [1, 2, 3][max(i - 2000000, 0)])))' R001 'index 3 is out of range for length 3'
panics 'print(count(range(0, 40000), i => [spin(i)][i / 20000] == 0))' R001 'index 1 is out of range for length 1'
exit $bad
