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

# enums: the same checks after an enum, with e: E, c: C and n: int in scope
plain=$(declare -f prog)
prog() {
    printf 'enum E {\n    Num(int)\n    Pair(int, str)\n    Nothing\n}\nenum C { Red, Green, Blue }\nconst K = 3\nfn twice(x: int) -> int {\n    return x * 2\n}\nfn use(e: E, c: C, n: int, s: str) -> int {\n    %s\n    return 0\n}\nfn main() {\n}\n' "$1"
}
fixed 'switch n { case 1: return 1; case -2 -> return 2; default: return 3 }' 'match n { 1 => return 1, -2 => return 2, _ => return 3 }'
fixed 'switch (c) { case Red: return 1; default: return 3; }' 'match (c) { Red => return 1, _ => return 3 }'
fixed 'match c { Red -> print(1); Green|Blue => {}; }' 'match c { Red => print(1), Green|Blue => {} }'
fixed 'match c { Red => print(1), else => {} }' 'match c { Red => print(1), _ => {} }'
fixed 'match c { Red, Green => print(1), Blue => {} }' 'match c { Red | Green => print(1), Blue => {} }'
fixed 'match c { C::Red => print(1), Gren => {}, _ => {} }' 'match c { C.Red => print(1), Green => {}, _ => {} }'
fixed 'match e { E::Pair(..) => print(1), Num => {}, Nothing() => {} }' 'match e { E.Pair(_, _) => print(1), Num(_) => {}, Nothing => {} }'
fixed 'match s[0] { "a" => print(1), _ => {} }' "match s[0] { 'a' => print(1), _ => {} }"
fixed "match s { 'a' => print(1), _ => {} }" 'match s { "a" => print(1), _ => {} }'
fixed 'match c { Red | Green | Blue => print(1), _ => {} }' 'match c { Red | Green | Blue => print(1),  }'
fixed 'let x = [E::Num(1), Nothin, E.Nothing()]' 'let x = [E.Num(1), Nothing, E.Nothing]'
fixed 'let x = "c" + c' 'let x = "c" + str(c)'
fixed 'let x = map([1], Num)' 'let x = map([1], x => Num(x))'
fixed 'let x = switch n { 1 => 2, _ => 3 };' 'let x = match n { 1 => 2, _ => 3 }'
wrong 'match e { Num(_) => {} }' E008 'this `match` does not cover: Pair(int, str), Nothing'
wrong 'match n == 1 { true => {} }' E008 'does not cover: false'
wrong 'match n { 1 => {} }' E008 'does not cover: `_ => ...` for all other values'
wrong 'match n { 3 => {}, K => {}, _ => {} }' E008 '`K` is already matched above'
wrong 'match c { Red => {}, Red | Blue => {}, _ => {} }' E008 '`Red` is already matched above'
wrong 'match c { _ => {}, Red => {} }' E008 'this arm is never reached'
wrong 'match c { Red | _ => {} }' E008 'write it alone'
wrong 'match e { Num(x) | Pair(x, _) => {}, _ => {} }' E002 'alternatives with `|` cannot give names'
wrong 'match e { Num(x, y) => {}, _ => {} }' E006 '`Num` has 1 value(s), but the pattern has 2'
wrong 'match e { Num(1) => {}, _ => {} }' E002 'a value in a pattern gets a name or `_`'
wrong 'match e { Pair(Num(a), _) => {}, _ => {} }' E002 'patterns cannot be nested'
wrong 'match n { 1 if c == Red => {}, _ => {} }' E002 'a pattern has no condition'
wrong 'match n { 1..5 => {}, _ => {} }' E002 'a pattern cannot be a range'
wrong 'match n { x => {} }' E005 'a pattern for int is a literal, a constant or `_`, found `x`'
wrong 'match 1.5 { _ => {} }' E006 '`match` works on an enum, int, str or bool, found float'
wrong 'match e { C.Red => {}, _ => {} }' E006 'this value is of type E, not `C`'
wrong 'match e { Num(x) => x = 1, _ => {} }' E007 'is a parameter, loop or pattern variable'
wrong 'if e == Nothing { return 1 }' E006 'which has variants with values; use `match`'
wrong 'print(e)' E006 '`print` takes int, float, bool or str, found E'
wrong 'let x = Num(1, 2)' E006 '`Num` has 1 value(s), got 2; write Num(int)'
wrong 'let x = Num' E006 '`Num` has 1 value(s), got 0; write Num(int)'
wrong 'let x = E.Foo' E005 'E has no variant `Foo`; variants: Num, Pair, Nothing'
wrong 'let x = 1 + match n { _ => 1 }' E002 '`match` can be a value only right after'
wrong 'let x = match n { 1 => 1, _ => "a" }' E006 'the value of this arm must be int, found str'
wrong 'let x = match n { 1 => 1, _ => { print(1) } }' E008 'this arm must be one expression, or end with'
wrong 'let x = match n { 1 => return 1, _ => return 2 }' E006 'no arm of this `match` gives a value'
wrong 'let x = match n { 1 => 1, _ => print(1) }' E006 'this call returns nothing'
# whole files
file() { # BEFORE AFTER
    printf "$1" > a.fledge; printf "$2" > b.fledge
    "$fledge" fix a.fledge > out; cmp -s a.fledge b.fledge && "$fledge" check a.fledge > /dev/null || { echo "FAIL $1"; cat out; diff a.fledge b.fledge; bad=1; }
}
file 'enum E { A(x: int, y: [E]), B(Box<E>) }\nfn f(e: E) -> int {\n    match e {\n        E::A(x, _) => x,\n        B(b) => f(b),\n    }\n}\n' 'enum E { A(int, [E]), B(E) }\nfn f(e: E) -> int {\n    return match e {\n        E.A(x, _) => x,\n        B(b) => f(b),\n    }\n}\n'
file 'fn f(n: int) -> int {\n    match n {\n        1 => { print(n)\n            5 }\n        _ => n\n    }\n}\n' 'fn f(n: int) -> int {\n    match n {\n        1 => { print(n)\n            return 5 }\n        _ => return n\n    }\n}\n'
bad_file() { # TEXT CODE MESSAGE
    printf "$1" > a.fledge
    "$fledge" check a.fledge > out && { echo "FAIL accepted: $1"; bad=1; }
    grep -q "\"code\":\"$2\"" out && grep -qF -- "$3" out && ! grep -q '"fix"' out || { echo "FAIL $1"; cat out; bad=1; }
}
bad_file 'enum A { X, X }' E004 'variant `X` is already defined'
bad_file 'struct A { x: int }\nenum A { X }' E004 'type `A` is already defined'
bad_file 'enum A { X { r: int } }' E002 'the values of a variant have no names'
bad_file 'enum A { }' E002 'an enum needs at least one variant'
bad_file 'enum A { X }\nenum B { X, Y }\nfn f() {\n    let a = X\n}' E005 'several enums have a variant `X`; write A.X or B.X'
bad_file 'enum A { X(int) }\nfn f(m: {A: int}) {\n}' E006 'a map key must be int, long, u64, str or an enum without values, found A'
bad_file 'enum A { X(int) }\nfn f(a: A) -> int {\n    while true {\n        let x = match a { X(n) => break }\n    }\n}' E008 'can end without returning'
bad_file 'fn f() {\n    i64::max(1, 2)\n}' E002 'there is no `::`'
prog() {
    printf 'fn twice(x: int) -> int {\n    return x * 2\n}\nfn use(a: [int], x: float, n: long, h: u64) {\n    var y = 1\n    %s\n}\nfn main() {\n}\n' "$1"
}
# number types
fixed 'let q: i32 = 5' 'let q: int = 5'
fixed 'let q: i64 = 5' 'let q: long = 5'
fixed 'let q: usize = 5' 'let q: long = 5'
fixed 'let q: long long = 5' 'let q: long = 5'
fixed 'let q: unsigned long long = 5' 'let q: u64 = 5'
fixed 'let q: double = 5' 'let q: float = 5.0'
fixed 'let q: u8 = 5' 'let q: int = 5'
fixed 'let q: u32 = 5' 'let q: long = 5'
fixed 'let q: f32 = 1.5' 'let q: float = 1.5'
fixed 'let q: short = 5' 'let q: int = 5'
fixed 'let q: [short] = [5]' 'let q: [i16] = [5]'
fixed 'let q: [i32] = [5]' 'let q: [int] = [5]'
fixed 'let q: [byte] = [5]' 'let q: [u8] = [5]'
fixed 'let q: {u8: u8} = {}' 'let q: {int: u8} = {}'
fixed 'let t = twice(n)' 'let t = twice(int(n))'
fixed 'let t = chr(n + 1)' 'let t = chr(int(n + 1))'
fixed 'let t: u64 = a[0]' 'let t: u64 = u64(a[0])'
fixed 'let t: [f32] = [n, 5]' 'let t: [f32] = [float(n), 5.0]'
fixed 'let t = "n" + n + h' 'let t = "n" + str(n) + str(h)'
fixed 'let t = x * n' 'let t = x * float(n)'
fixed 'let t = a[h]' 'let t = a[int(h)]'
fixed 'let t = i64(5)' 'let t = long(5)'
wrong 'let q: [unsigned char] = []' E002 '`unsigned char` is u8 in Fledge; a variable is int'
wrong 'let q: [signed short int] = []' E002 '`signed short int` is i16 in Fledge'
wrong 'let q: int = n' E006 '`q` must be int, found long; make it long too, or write int(x) if it always fits'
wrong 'a[0] += n' E006 'the assigned value must be int, found long; make it long too'
wrong 'let q = twice(3000000000)' E006 'this number is too large for an int'
wrong 'let q = h + a[0]' E006 'both sides must have the same type, found u64 and int; convert one of them'
wrong 'let q = h < n' E006 'found u64 and long; convert one of them'
wrong 'let q: u64 = -5' E006 '-5 does not fit in u64'
wrong 'let q = 10000000000000000000' E001 'too large for long; only a u64 holds it'
wrong 'let q: u64 = 18446744073709551616' E001 'too large for long and u64; i128 and u128 hold it'
wrong 'let q: u64 = 340282366920938463463374607431768211456' E001 'this number is too large for every type'
wrong 'let q: [u8] = [1, 256]' E006 '256 does not fit in u8, which holds 0 to 255'
wrong 'let q: [i8] = [-129]' E006 '-129 does not fit in i8, which holds -128 to 127'
wrong 'let q: [u8] = a' E006 'must be [u8], found [int]; to convert all items, write map(items, x => x)'
wrong 'let q = u8(5)' E005 'storing an int checks its range'
wrong 'let q = 0xG1' E001 'invalid hexadecimal number'
wrong 'let q = 0b12' E001 'invalid binary number'
wrong 'h <<= 1.5' E006 'the assigned value must be u64, found float'
wrong 'let q: {i128: int} = {}' E006 'a map key must be int, long, u64, str or an enum without values, found i128'
wrong 'match i128(5) { _ => {} }' E006 '`match` works on an enum, int, str or bool, found i128'
wrong 'sort_by(a, x => i128(x))' E006 'this function gives i128'
wrong 'let q = unique([i128(5)])' E006 '`unique` takes [int] or [str], found [i128]'
wrong 'for i in 0..i128(5) { }' E006 'a range counts in int, long or u64, not in i128'
wrong 'let q = 18446744073709551616' E001 'i128 and u128 hold it'
wrong 'let q = 340282366920938463463374607431768211455' E001 'only a u128 holds this number'
wrong 'let q: u128 = -1' E006 '-1 does not fit in u128'
fixed 'let q: u128 = a[0]' 'let q: u128 = u128(a[0])'
fixed 'let q: [__int128] = [1]' 'let q: [i128] = [1]'
eval "$plain"

# runtime errors are the same in all modes
panics() {
    printf 'fn main() {\n    let e: [int] = []\n    let f: [float] = []\n    let n = len(args()) + 2147483647\n    let m = -n - 1\n    let u: [u8] = [5]\n    let w = long(n) * 2\n    %s\n}\nfn spin(n: int) -> int {\n    var k = n\n    while k > 0 || n > 30000 {\n        k -= 1\n    }\n    return 0\n}\n' "$1" > r.fledge
    local want="{\"ok\":false,\"runtime_error\":{\"code\":\"$2\",\"message\":\"$3\",\"line\":8}}"
    "$fledge" build r.fledge -o fast > /dev/null; "$fledge" build --release r.fledge -o release > /dev/null
    for c in "$fledge run r.fledge" ./fast ./release; do
        got=$($c 2>&1); [ $? = 101 ] && [ "$got" = "$want" ] || { echo "FAIL $c: $1: $got"; bad=1; }
    done
}
panics 'print(min(e))' R013 'min or max of an empty array'
panics 'print(max(f))' R013 'min or max of an empty array'
panics 'print(replace("a", "", "b"))' R012 'replace needs a text to look for that is not empty'
panics 'print(len(range(-2147483648, 2147483647)))' R005 'array size 4294967295 is negative or too large'
panics 'print(sum([2, 1, 0], x => 4 / x))' R002 'division by zero'
panics 'print(len(map([0, 5], x => [1, 2][x])))' R001 'index 5 is out of range for length 2'
# also when a later item fails first on another thread, or never ends
panics 'print(sum(range(0, 3000000), i => 10 / (i - 2999999) + 10 / (i - 1500000)))' R002 'division by zero'
panics 'print(len(map(range(0, 3000000), i => [1, 2, 3][max(i - 2000000, 0)])))' R001 'index 3 is out of range for length 3'
panics 'print(count(range(0, 40000), i => [spin(i)][i / 20000] == 0))' R001 'index 1 is out of range for length 1'
over='int overflow: the result does not fit in 32 bits; use long'
for e in 'n + 1' 'm - 1' 'n * 2' 'm * -1' '-m' 'abs(m)' 'n - m'; do panics "print($e)" R017 "$over"; done
panics 'push(u, n)' R017 '2147483647 does not fit in u8'
panics 'u[0] -= 6' R017 '-1 does not fit in u8'
panics 'u[0] *= 52' R017 '260 does not fit in u8'
panics 'u[n - n] = w' R017 '4294967294 does not fit in u8'
panics 'u[5] = n' R017 '2147483647 does not fit in u8'
panics 'let q: [i8] = [m + n + 129]' R017 '128 does not fit in i8'
panics 'let q: [i16] = array(3, m)' R017 '-2147483648 does not fit in i16'
panics 'let q: [u16] = map([1, -1], x => x)' R017 '-1 does not fit in u16'
panics 'let q: [u32] = [w, w + 2]' R017 '4294967296 does not fit in u32'
panics 'let q: {int: i8} = {1: n}' R017 '2147483647 does not fit in i8'
panics 'print(int(w))' R017 '4294967294 does not fit in int'
panics 'print(int(u64(0) - 1))' R017 '18446744073709551615 does not fit in int'
panics 'print(m / (n - n - 1))' R003 'division overflow: smallest int divided by -1'
panics 'print(u64(5) / u64(n - n))' R002 'division by zero'
panics 'print([1, 2][w])' R001 'index 4294967294 is out of range for length 2'
panics 'print([1, 2][m])' R001 'index -2147483648 is out of range for length 2'
panics 'print({u64(0) - 1: 1}[u64(w)])' R011 'key 4294967294 is not in the map'
panics 'print({1: 1}[m])' R011 'key -2147483648 is not in the map'
panics 'print(int(str(w)))' R015 '`4294967294` is out of range for int'
panics 'print(u64("-1"))' R015 '`-1` is out of range for u64'
panics 'print(int(i128(n) + 1))' R017 '2147483648 does not fit in int'
panics 'print(long(i128(w) * -w))' R017 '-18446744056529682436 does not fit in long'
panics 'print(long(~u128(0)))' R017 '340282366920938463463374607431768211455 does not fit in long'
panics 'print(int(~u128(0)))' R017 '340282366920938463463374607431768211455 does not fit in int'
panics 'print(i128(n) / (n - n))' R002 'division by zero'
panics 'print(u128(n) % u128(n - n))' R002 'division by zero'
panics 'print((i128(1) << 127) / (n - n - 1))' R003 'division overflow: smallest int divided by -1'
panics 'print(long("x"))' R015 '`x` is not a valid long'
panics 'print(len(filter(range(0, 3000000), i => i * 1000 > 5)))' R017 "$over"
panics 'print(len(map(range(0, 3000000), i => (3000000 - i) * 800 - 1000 / (i - 2900000))))' R017 "$over"
panics 'let q: [u8] = map(filter(range(0, 3000000), i => i % 7 == 0), i => i / 11000)' R017 '256 does not fit in u8'
exit $bad
