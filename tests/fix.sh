#!/bin/bash
# Checks that `fledge fix` repairs habits from other languages, and messages that must not have a fix.
# Usage: tests/fix.sh [path to fledge]
fledge=$(realpath "${1:-$(dirname "$0")/../target/release/fledge}")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir" || exit 1
bad=0
prog() {
    printf 'struct P {\n    n: int\n    s: str\n}\nfn twice(x: int) -> int {\n    return x * 2\n}\nfn name(p: P) -> str {\n    return p.s\n}\nfn use(a: [int], s: str, w: [str], m: {str: int}, p: P, ps: [P], x: f64) {\n    %s\n}\nfn main() {\n}\n' "$1"
}
# fixed BEFORE AFTER: the fixes turn one statement into the other, without errors left
fixed() {
    prog "$1" > a.fdg; prog "$2" > b.fdg
    "$fledge" fix a.fdg > out || { echo "FAIL not fixed: $1"; cat out; bad=1; return; }
    cmp -s a.fdg b.fdg || { echo "FAIL $1"; diff a.fdg b.fdg; bad=1; }
}
# wrong STATEMENT CODE TEXT: one error with this code and text, and no fix
wrong() {
    prog "$1" > a.fdg
    "$fledge" check a.fdg > out && { echo "FAIL accepted: $1"; bad=1; }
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
wrong 's.push("a")' FDG0005 'there are no methods; call a function: push(value, ...)'
fixed 'a.insert(0, 1)' 'insert(a, 0, 1)'
fixed 'let t = s[1:3] + s[:2] + s[2:]' 'let t = s[1..3] + s[..2] + s[2..]'
fixed 'let t = s.slice(1, 2) + w.slice(0, 1)[0]' 'let t = s[1..2] + w[0..1][0]'
fixed 'let t = s.substring(1, len(s))' 'let t = s[1..len(s)]'
fixed 'let t = a.indexOf(3) + a.index(4)' 'let t = find(a, 3) + find(a, 4)'
fixed 'let t = f"n = {x}" + F"{s}"' 'let t = $"n = {x}" + $"{s}"'
fixed 'let t = "n = ${x}, ${p.n} ${q} {{"' 'let t = $"n = {x}, {p.n} ${{q}} {{{{"'
fixed 'let t = "n = {x}"' 'let t = $"n = {x}"'
fixed 'let t = `n = ${x} {a}`' 'let t = $"n = {x} {{a}}"'
fixed 'let t = `say "hi"`' 'let t = "say \"hi\""'
fixed 'let t = "n = \(x)!"' 'let t = $"n = {x}!"'
fixed 'let t = "{s} \(x) {{"' 'let t = $"{{s}} {x} {{{{"'
fixed 'let t = format!("{} and {:?}", x, s)' 'let t = $"{x} and {s}"'
fixed 'println!("a {} b {}", x, a[0])' 'print($"a {x} b {a[0]}")'
fixed 'println!("plain")' 'print("plain")'
fixed 'println!("{{}} {x}")' 'print($"{{}} {x}")'
fixed 'let t = "v {}, {}".format(s, len(s) + 1)' 'let t = $"v {s}, {len(s) + 1}"'
fixed 'let t = $"{\"a\": 1}"' 'let t = $"{{\"a\": 1}}"'
fixed 'let t = $"{" + s + "}"' 'let t = $"{{" + s + "}}"'
fixed 'let t = $"{" + s + "-" + s + "}"' 'let t = $"{{" + s + "-" + s + "}}"'
fixed 'let t = $"a}" + $"{} x"' 'let t = $"a}}" + $"{{}} x"'
fixed 'let t = r"\d{4}-\d{1,2}"' 'let t = @"\d{4}-\d{1,2}"'
fixed 'let t = "\d{4}\.\\x\"y\""' 'let t = @"\d{4}\.\x""y"""'
fixed 'let t = "\d\n"' 'let t = "\\d\n"'
wrong 'let t = $"{a}"' FDG0006 'only int, f64, bool, str and enums without values go into a string, found [int]'
wrong 'let t = $"{p}"' FDG0006 'go into a string, found P'
wrong 'let t = $"{w}"' FDG0006 'found [str]; join(items, '
wrong 'let t = $"{x +}"' FDG0001 'and `x +` is not one; write `{{` and `}}` for braces'
wrong 'let t = $"{s"' FDG0001 'starts a value, as in'
wrong 'let t = "a
b"' FDG0001 'for text over several lines'
# plain strings keep their braces, and names that are no variables stay without a warning
prog 'let t = "{\"a\": 1} {} {y} ${z} \\d{4}" + @"{x}"' > a.fdg
"$fledge" check a.fdg > out && ! grep -q warnings out || { echo "FAIL plain braces"; cat out; bad=1; }
wrong 'let t = x[1..2]' FDG0006 'only a str or an array can be sliced, found f64'
wrong 'let t = m[1..2]' FDG0006 'only a str or an array can be sliced'
wrong 'let t = remove(s, 1)' FDG0006 '`remove` needs a map or an array, found str'
wrong 'let t = find(ps, p)' FDG0006 '`find` takes a str or an array of int, f64, bool or str, found [P]'
wrong 'insert(a, 0, "x")' FDG0006 'the inserted value must be int, found str'
wrong 'm.push(1)' FDG0005 'there are no methods'
wrong 'let f = x => x + 1' FDG0006 'the parameter types of this function are not known here; write them in a type, as in let f: fn(int) -> int'
wrong 'twice(x => x)' FDG0006 'this is a function, but int is wanted here'
wrong 'let f: fn(int) -> int = x => x > 1' FDG0006 'the value of this function must be int, found bool'
wrong 'let f: fn(int) -> int = (x, y) => x' FDG0006 'a fn(int) -> int takes 1 parameter(s), and this function takes 2'
wrong 'let f: fn(int) = x => x + 1' FDG0006 'a fn(int) gives nothing, so this function must be a call, such as print(x)'
wrong 'let f: fn(long) -> int = twice' FDG0006 'must be fn(long) -> int, found fn(int) -> int'
wrong 'let f = twice
    print(f)' FDG0006 'found fn(int) -> int'
wrong 'let f = twice
    let t = f("a")' FDG0006 'argument 1 of `f` must be int, found str'
wrong 'let f = twice
    let t = f(1, 2)' FDG0006 '`f` is a fn(int) -> int and takes 1 argument(s), got 2'
# arguments that do not fit, such as two swapped: one error with all of them
wrong 'use(s, a, w, m, p, ps, x)' FDG0006 'the arguments of `use` must be ([int], str, [str], {str: int}, P, [P], f64), found (str, [int], [str], {str: int}, P, [P], f64)'
# advice that an error above gave already is not given again
printf 'fn f() -> int! {\n    return 1\n}\nfn g(a: int, b: int) -> int {\n    return a + b\n}\nfn main() {\n    let x = f()\n    print(x + 1)\n    print(g(1, x))\n}\n' > a.fdg
"$fledge" check a.fdg > out
[ "$(grep -o 'passes it on' out | wc -l | tr -d ' ')" = 1 ] && grep -qF 'found int!; as above' out || { echo "FAIL the advice of an error is given twice"; cat out; bad=1; }
fixed 'let f: fn(u8) -> int = twice' 'let f: fn(int) -> int = twice'
wrong 'let f = twice
    let t = f == twice' FDG0006 'this operator does not work on fn(int) -> int'
wrong 'let f = twice
    let t = {f: 1}' FDG0006 'found fn(int) -> int'
wrong 'let f = twice
    let t = contains([f], f)' FDG0006 'found [fn(int) -> int]'
wrong 'let f = twice
    let b = map(w, f)' FDG0006 '`map` needs a function of (str) here, found fn(int) -> int'
wrong 'let b = map(a, name)' FDG0006 '`map` needs a function of (int) here, but `name` takes (P)'
wrong 'let b = filter(a, x => x + 1)' FDG0006 '`filter` needs a function that gives bool, found int'
wrong 'let b = map(a, (x, y) => x)' FDG0006 '`map` needs a function with 1 parameter(s), got 2'
wrong 'let b = map(a, name)' FDG0006 '`map` needs a function of (int) here, but `name` takes (P)'
wrong 'let b = map(a, x => push(a, x))' FDG0006 'this call returns nothing'
wrong 'let b = map(a, 5)' FDG0006 '`map` needs a function here: x => value, or the name of one'
wrong 'sort_by(ps, p => p)' FDG0006 '`sort_by` needs x => key, where the key is int, f64 or str; this function gives P'
wrong 'sort_by(a, (x, y) => x)' FDG0006 '`sort_by` needs (a, b) => bool'
wrong 'let b = map(a, x => y)' FDG0005 'unknown name `y`'
wrong 'let b = map(a, x => x) + x2' FDG0005 'unknown name `x2`'
wrong 'let b = map(s, c => c)' FDG0006 '`map` needs an array, found str'
wrong 'let b = sum(w)' FDG0006 '`sum` takes [int] or [f64], found [str]'
wrong 'let b = sum(w, t => t)' FDG0006 '`sum` adds int or f64 values, found str'
wrong 'let b = min(a, 1, 2)' FDG0006 '`min` takes 1 or 2 argument(s), got 3'
wrong 'let b = unique(ps)' FDG0006 '`unique` takes [int] or [str], found [P]'
wrong 'let b = contains(ps, p)' FDG0006 'use any(items, x => ...)'
wrong 'let b = copy(p)' FDG0006 '`copy` takes an array or a map, found P'
wrong 'let b = map(a, x => { let y = x })' FDG0002 'expected a value'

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
wrong 'match e { Num(_) => {} }' FDG0008 'this `match` does not cover: Pair(int, str), Nothing'
wrong 'match n == 1 { true => {} }' FDG0008 'does not cover: false'
wrong 'match n { 1 => {} }' FDG0008 'does not cover: `_ => ...` for all other values'
wrong 'match n { 3 => {}, K => {}, _ => {} }' FDG0008 '`K` is already matched above'
wrong 'match c { Red => {}, Red | Blue => {}, _ => {} }' FDG0008 '`Red` is already matched above'
wrong 'match c { _ => {}, Red => {} }' FDG0008 'this arm is never reached'
wrong 'match c { Red | _ => {} }' FDG0008 'write it alone'
wrong 'match e { Num(x) | Pair(x, _) => {}, _ => {} }' FDG0002 'alternatives with `|` cannot give names'
wrong 'match e { Num(x, y) => {}, _ => {} }' FDG0006 '`Num` has 1 value(s), but the pattern has 2'
wrong 'match e { Num(1) => {}, _ => {} }' FDG0002 'a value in a pattern gets a name or `_`'
wrong 'match e { Pair(Num(a), _) => {}, _ => {} }' FDG0002 'patterns cannot be nested'
wrong 'match n { 1 if c == Red => {}, _ => {} }' FDG0002 'a pattern has no condition'
wrong 'match n { 1..5 => {}, _ => {} }' FDG0002 'a pattern cannot be a range'
wrong 'match n { x => {} }' FDG0005 'a pattern for int is a literal, a constant or `_`, found `x`'
wrong 'match 1.5 { _ => {} }' FDG0006 '`match` works on an enum, int, str or bool, found f64'
wrong 'match e { C.Red => {}, _ => {} }' FDG0006 'this value is of type E, not `C`'
wrong 'match e { Num(x) => x = 1, _ => {} }' FDG0007 'is a parameter, loop or pattern variable'
wrong 'if e == Nothing { return 1 }' FDG0006 'which has variants with values; use `match`'
wrong 'print(e)' FDG0006 '`print` takes int, f64, bool or str, found E'
wrong 'let x = Num(1, 2)' FDG0006 '`Num` has 1 value(s), got 2; write Num(int)'
wrong 'let x = Num' FDG0006 '`Num` has 1 value(s), got 0; write Num(int)'
wrong 'let x = E.Foo' FDG0005 'E has no variant `Foo`; variants: Num, Pair, Nothing'
wrong 'let x = 1 + match n { _ => 1 }' FDG0002 '`match` can be a value only right after'
wrong 'let x = match n { 1 => 1, _ => "a" }' FDG0006 'the value of this arm must be int, found str'
wrong 'let x = match n { 1 => 1, _ => { print(1) } }' FDG0008 'this arm must be one expression, or end with'
wrong 'let x = match n { 1 => return 1, _ => return 2 }' FDG0006 'no arm of this `match` gives a value'
wrong 'let x = match n { 1 => 1, _ => print(1) }' FDG0006 'this call returns nothing'
# whole files
file() { # BEFORE AFTER
    printf "$1" > a.fdg; printf "$2" > b.fdg
    "$fledge" fix a.fdg > out; cmp -s a.fdg b.fdg && "$fledge" check a.fdg > /dev/null || { echo "FAIL $1"; cat out; diff a.fdg b.fdg; bad=1; }
}
file 'enum E { A(x: int, y: [E]), B(Box<E>) }\nfn f(e: E) -> int {\n    match e {\n        E::A(x, _) => x,\n        B(b) => f(b),\n    }\n}\n' 'enum E { A(int, [E]), B(E) }\nfn f(e: E) -> int {\n    return match e {\n        E.A(x, _) => x,\n        B(b) => f(b),\n    }\n}\n'
file 'fn f(n: int) -> int {\n    match n {\n        1 => { print(n)\n            5 }\n        _ => n\n    }\n}\n' 'fn f(n: int) -> int {\n    match n {\n        1 => { print(n)\n            return 5 }\n        _ => return n\n    }\n}\n'
bad_file() { # TEXT CODE MESSAGE
    printf "$1" > a.fdg
    "$fledge" check a.fdg > out && { echo "FAIL accepted: $1"; bad=1; }
    grep -q "\"code\":\"$2\"" out && grep -qF -- "$3" out && ! grep -q '"fix"' out || { echo "FAIL $1"; cat out; bad=1; }
}
bad_file 'enum A { X, X }' FDG0004 'variant `X` is already defined'
bad_file 'struct A { x: int }\nenum A { X }' FDG0004 'type `A` is already defined'
bad_file 'enum A { X { r: int } }' FDG0002 'the values of a variant have no names'
bad_file 'enum A { }' FDG0002 'an enum needs at least one variant'
bad_file 'enum A { X }\nenum B { X, Y }\nfn f() {\n    let a = X\n}' FDG0005 'several enums have a variant `X`; write A.X or B.X'
bad_file 'enum A { X(int) }\nfn f(m: {A: int}) {\n}' FDG0006 'a map key must be int, long, u64, str or an enum without values, found A'
bad_file 'enum A { X(int) }\nfn f(a: A) -> int {\n    while true {\n        let x = match a { X(n) => break }\n    }\n}' FDG0008 'can end without returning'
bad_file 'fn f() {\n    i64::max(1, 2)\n}' FDG0002 'there is no `::`'
prog() {
    printf 'fn twice(x: int) -> int {\n    return x * 2\n}\nfn use(a: [int], x: f64, n: long, h: u64) {\n    var y = 1\n    %s\n}\nfn main() {\n}\n' "$1"
}
# number types; synonyms of type names are accepted as they are
accepted() {
    prog "$1" > a.fdg
    "$fledge" check a.fdg > out || { echo "FAIL not accepted: $1"; cat out; bad=1; }
}
accepted 'let q: i32 = 5'
accepted 'let q: i64 = 5'
accepted 'let q: [short] = [5]'
accepted 'let q: [byte] = [5]'
accepted 'let q: {int: ushort} = {}'
accepted 'let q: [sbyte] = [5]'
accepted 'let q: [uint] = [5]'
accepted 'let q: ulong = 5'
accepted 'let t = i64(5) + i32(2)'
accepted 'let q: double = 5.0'
fixed 'let q: Int = 5' 'let q: int = 5'
fixed 'let q: usize = 5' 'let q: long = 5'
fixed 'let q: long long = 5' 'let q: long = 5'
fixed 'let q: unsigned long long = 5' 'let q: u64 = 5'
fixed 'let q: double = 5' 'let q: double = 5.0'
fixed 'let q: u8 = 5' 'let q: int = 5'
fixed 'let q: u32 = 5' 'let q: long = 5'
fixed 'let q: short = 5' 'let q: int = 5'
fixed 'let q: [int16_t] = [5]' 'let q: [i16] = [5]'
fixed 'let q: [uint8] = [5]' 'let q: [u8] = [5]'
fixed 'let q: {u8: u8} = {}' 'let q: {int: u8} = {}'
fixed 'let t = twice(n)' 'let t = twice(int(n))'
fixed 'let t = chr(n + 1)' 'let t = chr(int(n + 1))'
fixed 'let t: u64 = a[0]' 'let t: u64 = u64(a[0])'
fixed 'let t: [f32] = [n, 5]' 'let t: [f32] = [f32(n), 5.0]'
fixed 'let t = "n" + n + h' 'let t = "n" + str(n) + str(h)'
fixed 'let t = x * n' 'let t = x * f64(n)'
fixed 'let t = a[h]' 'let t = a[int(h)]'
fixed 'let t = is_float("1")' 'let t = is_f64("1")'
# f32 and f64: float is f32, double f64; literals take the expected type
accepted 'let q: float = 0.5'
accepted 'let q: f32 = 0.5 * 3.0'
accepted 'let q = float(2) + f32(1) + f32(n)'
accepted 'let q: [float] = [0.5, -1.0]'
accepted 'let q: double = x + 0.1'
fixed 'let q = 1.5f' 'let q = f32(1.5)'
fixed 'let q = 2f * 1.0F' 'let q = f32(2.0) * f32(1.0)'
fixed 'let q = 1.5f64 + 2d' 'let q = 1.5 + 2.0'
fixed 'let q = 1.5f32' 'let q = f32(1.5)'
fixed 'let q: Float = 1.5' 'let q: f32 = 1.5'
fixed 'let q: number = 1.5' 'let q: f64 = 1.5'
fixed 'let q = f32(1.0) + x' 'let q = f64(f32(1.0)) + x'
fixed 'let q: float = x' 'let q: float = f32(x)'
# an f64 inside an f32 expression: one f32(...) around the f64 side, not f64(1.0), which would only move the error
fixed 'let q: f32 = 1.0 - x' 'let q: f32 = 1.0 - f32(x)'
fixed 'let q: [f32] = [f32(n) * 0.2 * (1.0 - x / f64(n))]' 'let q: [f32] = [f32(n) * 0.2 * (1.0 - f32(x / f64(n)))]'
fixed 'let q: f32 = 0.123456789' 'let q: f64 = 0.123456789'
fixed 'let q: float = 1.0 / 3.0 + 0.1234567891' 'let q: f64 = 1.0 / 3.0 + 0.1234567891'
wrong 'let q: f32 = 1e39' FDG0006 '1e39 is too large for f32'
wrong 'let q = 1e400' FDG0006 '1e400 is too large for f64, which holds up to 1.8e308; write `1.0/0.0` (math.INF) for infinity'
wrong 'let q: f32 = -1e400' FDG0006 '1e400 is too large for f64'
wrong 'print($"a {abs(1_0e400)} b")' FDG0006 '10e400 is too large for f64'
wrong 'let q = if 1.0<2e308 { 1 } else { 2 }' FDG0006 '2e308 is too large for f64'
wrong 'match 1 { 1e400 => print(1), _ => print(2) }' FDG0006 '1e400 is too large for f64'
fixed 'let q: float = n' 'let q: float = f32(n)'
wrong 'let q: [unsigned char] = []' FDG0002 '`unsigned char` is u8 in Fledge; a variable is int'
wrong 'let q: [signed short int] = []' FDG0002 '`signed short int` is i16 in Fledge'
wrong 'let q: int = n' FDG0006 '`q` must be int, found long; make it long too, or write int(x) if it always fits'
wrong 'a[0] += n' FDG0006 'the assigned value must be int, found long; make it long too'
wrong 'let q = twice(3000000000)' FDG0006 'this number is too large for an int'
wrong 'let q = h + a[0]' FDG0006 'both sides must have the same type, found u64 and int; convert one of them'
wrong 'let q = h < n' FDG0006 'found u64 and long; convert one of them'
wrong 'let q: u64 = -5' FDG0006 '-5 does not fit in u64'
wrong 'let q = 10000000000000000000' FDG0001 'too large for long; only a u64 holds it'
wrong 'let q: u64 = 18446744073709551616' FDG0001 'too large for long and u64; i128 and u128 hold it'
wrong 'let q: u64 = 340282366920938463463374607431768211456' FDG0001 'this number is too large for every type'
wrong 'let q: [u8] = [1, 256]' FDG0006 '256 does not fit in u8, which holds 0 to 255'
wrong 'let q: [i8] = [-129]' FDG0006 '-129 does not fit in i8, which holds -128 to 127'
wrong 'let q: [u8] = a' FDG0006 'must be [u8], found [int]; to convert all items, write map(items, x => x)'
wrong 'let q = u8(5)' FDG0005 'storing an int checks its range'
wrong 'let q = 0xG1' FDG0001 'invalid hexadecimal number'
wrong 'let q = 0b12' FDG0001 'invalid binary number'
wrong 'h <<= 1.5' FDG0006 'the assigned value must be u64, found f64'
wrong 'let q: {i128: int} = {}' FDG0006 'a map key must be int, long, u64, str or an enum without values, found i128'
wrong 'match i128(5) { _ => {} }' FDG0006 '`match` works on an enum, int, str or bool, found i128'
wrong 'sort_by(a, x => i128(x))' FDG0006 'this function gives i128'
wrong 'let q = unique([i128(5)])' FDG0006 '`unique` takes [int] or [str], found [i128]'
wrong 'for i in 0..i128(5) { }' FDG0006 'a range counts in int, long or u64, not in i128'
wrong 'let q = 18446744073709551616' FDG0001 'i128 and u128 hold it'
wrong 'let q = 340282366920938463463374607431768211455' FDG0001 'only a u128 holds this number'
wrong 'let q: u128 = -1' FDG0006 '-1 does not fit in u128'
fixed 'let q: u128 = a[0]' 'let q: u128 = u128(a[0])'
fixed 'let q: [__int128] = [1]' 'let q: [i128] = [1]'
eval "$plain"

# optional values and results, with o: int?, r: int!, k: str!Kind and s: str in a function that returns int!
prog() {
    printf 'enum Kind {\n    Missing\n    Bad(int)\n}\nfn find(a: [int], x: int) -> int? {\n    return none\n}\nfn half(n: int) -> int! {\n    return n / 2\n}\nfn save(s: str) -> ! {\n}\nfn use(a: [int], o: int?, r: int!, k: str!Kind, s: str) -> int! {\n    %s\n    return 0\n}\nfn main() {\n}\n' "$1"
}
fixed 'let v: Option<int> = none' 'let v: int? = none'
fixed 'let v: Optional<[str]> = none' 'let v: [str]? = none'
fixed 'let v: Result<int, String> = r' 'let v: int! = r'
fixed 'let v: Result<str, Kind> = k' 'let v: str!Kind = k'
fixed 'let v: [Result<(), Kind>] = []' 'let v: [!Kind] = []'
fixed 'let v: int? = null' 'let v: int? = none'
fixed 'let v: int? = nil' 'let v: int? = none'
fixed 'let v: int? = None' 'let v: int? = none'
fixed 'let v: int? = Some(3)' 'let v: int? = 3'
fixed 'return Ok(1)' 'return 1'
fixed 'return Err("bad")' 'fail("bad")'
fixed 'return Err(s + "!")' 'fail(s + "!")'
fixed 'let v = r.unwrap()' 'let v = r?'
fixed 'let v = r.expect("x")' 'let v = r?'
fixed 'let v = r.unwrap_or(0)' 'let v = r ?? 0'
fixed 'let v = o.unwrap_or(0) + 1' 'let v = (o ?? 0) + 1'
fixed 'throw "bad"' 'fail("bad")'
fixed 'throw s + "!"' 'fail(s + "!")'
fixed 'throw new Error("bad")' 'fail("bad")'
fixed 'raise ValueError(s)' 'fail(s)'
fixed 'half(2)' 'half(2)?'
fixed 'save(s)' 'save(s)?'
fixed 'let v = try half(2)' 'let v = half(2)?'
fixed 'if let Some(v) = o { print(v) }' 'if let v = o { print(v) }'
fixed 'if let Ok(v) = r { print(v) }' 'if let v = r { print(v) }'
fixed 'fail(1)' 'fail(str(1))'
wrong 'let v = o + 1' FDG0006 'found int? and int; it may be none: use `if let x = value'
wrong 'let v: int = r' FDG0006 '`v` must be int, found int!; it may be an error: `f()?` passes it on'
wrong 'let v = twice(r)' FDG0005 'unknown function'
wrong 'let v = none' FDG0006 '`none` needs a known type'
wrong 'let v: int = none' FDG0006 'here a int is expected; declare it as int?'
wrong 'let v = o?' FDG0006 '`?` returns the none from this function, but the function returns int!'
wrong 'let v = s?' FDG0006 '`?` takes a T! or T?'
wrong 'let v = s ?? 1' FDG0006 'the left side must be a T? or T!, found str'
wrong 'let v = save(s) ?? 1' FDG0006 'this result has no value'
wrong 'let v = o ?? "x"' FDG0006 'the value after `??` must be int, found str'
wrong 'let v = map(a, x => half(x)?)' FDG0006 '`?` cannot return from an inline function'
wrong 'let t: (int, int) = 1' FDG0002 'there are no tuples; write a struct with a field for each value'
wrong 'let f: (fn(int) -> int)? = 3' FDG0006 '`f` must be (fn(int) -> int)?, found int'
printf 'use csv\nfn main() {\n\tlet n = map(["a"], t => count(csv.reader(t), r => len(r)>0))\n\tprint(len(n))\n}\n' > a.fdg
"$fledge" check a.fdg > out; grep -qF 'a stream may end with an error, which an inline function cannot return' out || { echo "FAIL a stream in an inline function"; cat out; bad=1; }
wrong 'if let v = s { print(v) }' FDG0006 '`if let` takes a T? or T!'
wrong 'if let v = o { print(v) } else e { print(e) }' FDG0006 'int? has no error to name'
wrong 'if let v = save(s) { print(1) }' FDG0006 'this result has no value to name'
wrong 'let v = fail("x")' FDG0002 '`fail(...)` is a statement'
wrong 'if o < none { print(1) }' FDG0006 'this operator does not work on int?; it may be none'
wrong 'if half(1) == none { print(1) }' FDG0006 'only a T? can be none'
wrong 'let v: int?? = 1' FDG0002 'expected'
wrong 'let v: [int]!s = []' FDG0005 'unknown type `s`'
wrong 'try { half(1) }' FDG0003 'Fledge has no exceptions'
wrong 'let v = Err("x")' FDG0005 'an error is returned with `fail(...)`'
eval "$plain"
prog() {
    printf 'fn half(n: int) -> int! {\n    return n / 2\n}\nfn use(o: int?) -> int {\n    %s\n    return 0\n}\nfn main() {\n}\n' "$1"
}
wrong 'half(2)' FDG0008 'this call can fail, and its error is not handled'
wrong 'fail("x")' FDG0006 'write `-> int!` in its header'
wrong 'let v = half(2)?' FDG0006 'so it must return a T! or T?, not int'
wrong 'return o' FDG0006 'the returned value must be int, found int?; it may be none'
eval "$plain"

# runtime errors are the same in all modes. All cases are in one program, each in a function and on a line of its own,
# and standard input says which one runs: macOS checks each new program at its first start, which takes seconds on a busy
# machine. `any` hides a number, as an index that is always wrong does not compile. `n` stays as it is, also in what the
# compiler knows of it: args() is empty, so the number of the case is no argument.
cases=() codes=() texts=()
panics() { cases+=("$1"); codes+=("$2"); texts+=("$3"); }
run_panics() {
    local i c got want
    {
        for i in "${!cases[@]}"; do
            printf 'fn case%d() {\n    let e: [int] = []\n    let f: [f64] = []\n    let n = len(args()) + 2147483647\n    let m = -n - 1\n    let u: [u8] = [5]\n    let w = long(n) * 2\n    %s\n}\n' "$i" "${cases[i]}"
        done
        printf 'fn spin(n: int) -> int {\n    var k = n\n    while k > 0 || n > 30000 {\n        k -= 1\n    }\n    return 0\n}\nfn any(n: long) -> long {\n    return n\n}\nfn main() {\n    let k = int(trim(read_input()))\n'
        for i in "${!cases[@]}"; do printf '    if k == %d { case%d() }\n' "$i" "$i"; done
        printf '}\n'
    } > r.fdg
    rm -f fast release
    "$fledge" build r.fdg -o fast > out || { echo "FAIL build: $(head -c 800 out)"; bad=1; return; }
    "$fledge" build --release r.fdg -o release > out || { echo "FAIL build --release: $(head -c 800 out)"; bad=1; return; }
    for i in "${!cases[@]}"; do
        want="{\"ok\":false,\"runtime_error\":{\"code\":\"${codes[i]}\",\"message\":\"${texts[i]}\",\"at\":\"$((i * 9 + 8))\"}}"
        for c in "$fledge run r.fdg" "$fledge run --interpret r.fdg" ./fast ./release; do
            got=$($c 2>&1 <<<"$i"); [ $? = 101 ] && [ "$got" = "$want" ] || { echo "FAIL $c: ${cases[i]}: $got"; bad=1; }
        done
    done
}
panics 'print(min(e))' FDG1013 'min or max of an empty array'
panics 'print(max(f))' FDG1013 'min or max of an empty array'
panics 'print(replace("a", "", "b"))' FDG1012 'replace needs a text to look for that is not empty'
panics 'print(len(range(-2147483648, 2147483647)))' FDG1005 'array size 4294967295 is negative or too large'
panics 'print(sum([2, 1, 0], x => 4 / x))' FDG1002 'division by zero'
panics 'print(len(map([0, 5], x => [1, 2][x])))' FDG1001 'index 5 is out of range for length 2'
# also when a later item fails first on another thread, or never ends
panics 'print(sum(range(0, 3000000), i => 10 / (i - 2999999) + 10 / (i - 1500000)))' FDG1002 'division by zero'
panics 'print(len(map(range(0, 3000000), i => [1, 2, 3][max(i - 2000000, 0)])))' FDG1001 'index 3 is out of range for length 3'
panics 'print(count(range(0, 40000), i => [spin(i)][i / 20000] == 0))' FDG1001 'index 1 is out of range for length 1'
over='int overflow: the result does not fit in 32 bits; use long'
for e in 'n + 1' 'm - 1' 'n * 2' 'm * -1' '-m' 'abs(m)' 'n - m'; do panics "print($e)" FDG1017 "$over"; done
panics 'push(u, n)' FDG1017 '2147483647 does not fit in u8'
panics 'u[0] -= 6' FDG1017 '-1 does not fit in u8'
panics 'u[0] *= 52' FDG1017 '260 does not fit in u8'
panics 'u[n - n] = w' FDG1017 '4294967294 does not fit in u8'
panics 'u[any(5)] = n' FDG1017 '2147483647 does not fit in u8'
panics 'let q: [i8] = [m + n + 129]' FDG1017 '128 does not fit in i8'
panics 'let q: [i16] = array(3, m)' FDG1017 '-2147483648 does not fit in i16'
panics 'let q: [u16] = map([1, -1], x => x)' FDG1017 '-1 does not fit in u16'
panics 'let q: [u32] = [w, w + 2]' FDG1017 '4294967296 does not fit in u32'
panics 'let q: {int: i8} = {1: n}' FDG1017 '2147483647 does not fit in i8'
panics 'print(int(w))' FDG1017 '4294967294 does not fit in int'
panics 'print(int(u64(0) - 1))' FDG1017 '18446744073709551615 does not fit in int'
panics 'print(m / (n - n - 1))' FDG1003 'division overflow: smallest int divided by -1'
# a literal -1 too (the JIT read the literal as 0xFFFFFFFF and skipped the check)
panics 'print(m / -1)' FDG1003 'division overflow: smallest int divided by -1'
panics 'print(m % -1)' FDG1003 'division overflow: smallest int divided by -1'
panics 'print(long(m) * 4294967296 / -1)' FDG1003 'division overflow: smallest int divided by -1'
panics 'print(u64(5) / u64(n - n))' FDG1002 'division by zero'
panics 'print([1, 2][any(w)])' FDG1001 'index 4294967294 is out of range for length 2'
panics 'print([1, 2][any(m)])' FDG1001 'index -2147483648 is out of range for length 2'
panics 'print({u64(0) - 1: 1}[u64(w)])' FDG1011 'key 4294967294 is not in the map'
panics 'print({1: 1}[m])' FDG1011 'key -2147483648 is not in the map'
panics 'print(int(str(w)))' FDG1015 '`4294967294` is out of range for int'
panics 'print(u64("-1"))' FDG1015 '`-1` is out of range for u64'
panics 'print(int(i128(n) + 1))' FDG1017 '2147483648 does not fit in int'
panics 'print(long(i128(w) * -w))' FDG1017 '-18446744056529682436 does not fit in long'
panics 'print(long(~u128(0)))' FDG1017 '340282366920938463463374607431768211455 does not fit in long'
panics 'print(int(~u128(0)))' FDG1017 '340282366920938463463374607431768211455 does not fit in int'
panics 'print(i128(n) / (n - n))' FDG1002 'division by zero'
panics 'print(u128(n) % u128(n - n))' FDG1002 'division by zero'
panics 'print((i128(1) << 127) / (n - n - 1))' FDG1003 'division overflow: smallest int divided by -1'
panics 'print(long("x"))' FDG1015 '`x` is not a valid long'
panics 'print(len(u[any(2)..]))' FDG1006 'slice start 2 is out of range for end 1'
panics 'print(len(u[..any(2)]))' FDG1006 'slice end 2 is out of range for length 1'
panics 'print("ab"[any(1)..n - n])' FDG1006 'slice start 1 is out of range for end 0'
panics 'insert(u, n - n + 2, 1)' FDG1001 'index 2 is out of range for length 1'
panics 'print(remove(e, n - n))' FDG1001 'index 0 is out of range for length 0'
panics 'print(len(filter(range(0, 3000000), i => i * 1000 > 5)))' FDG1017 "$over"
panics 'print(len(map(range(0, 3000000), i => (3000000 - i) * 800 - 1000 / (i - 2900000))))' FDG1017 "$over"
panics 'let q: [u8] = map(filter(range(0, 3000000), i => i % 7 == 0), i => i / 11000)' FDG1017 '256 does not fit in u8'
run_panics

# A map in a match expression needs the same separator with or without parentheses.
prog 'let v = match 1 { 1 => {0:0}, _ => {1:1} }' > a.fdg
"$fledge" check a.fdg || bad=1
wrong 'let v = match 1 { 1 => {0:0} _ => {1:1} }' FDG0002 'after an arm'
wrong 'let v = match 1 { 1 => ({0:0}) _ => {1:1} }' FDG0002 'after an arm'
# A real error type can still be named where.
printf 'enum where { A }\nfn f() -> int!where { return 1 }\nfn main() {}\n' > a.fdg
"$fledge" check a.fdg || bad=1
file 'fn f[T](x: T) -> T! where T: Ord { return x }\nfn main() {}\n' 'fn f[T: ord](x: T) -> T! { return x }\nfn main() {}\n'
file 'fn f[T](x: [T]) -> [T]! where T: Ord { return x }\nfn main() {}\n' 'fn f[T: ord](x: [T]) -> [T]! { return x }\nfn main() {}\n'

# generics: habits of Rust, TypeScript, Java and C#, and errors without a fix
file 'fn f<T>(x: T) -> T {\n    return x\n}\nfn main() {\n    print(f<int>(1))\n}\n' 'fn f[T](x: T) -> T {\n    return x\n}\nfn main() {\n    print(f[int](1))\n}\n'
file 'fn f<T: Ord + Copy>(a: T, b: T) -> bool {\n    return a < b\n}\nfn main() {\n}\n' 'fn f[T: ord](a: T, b: T) -> bool {\n    return a < b\n}\nfn main() {\n}\n'
file 'fn f<T>(a: T, b: T) -> bool where T: PartialOrd {\n    return a < b\n}\nfn main() {\n}\n' 'fn f[T: ord](a: T, b: T) -> bool {\n    return a < b\n}\nfn main() {\n}\n'
file 'fn f<T extends Comparable<T>>(a: T[]) -> T {\n    return a[0]\n}\nfn main() {\n}\n' 'fn f[T: ord](a: [T]) -> T {\n    return a[0]\n}\nfn main() {\n}\n'
file 'fn f[T](a: T, b: T) -> bool {\n    return a < b\n}\nfn g[K](m: {K: int}) {\n}\nfn main() {\n}\n' 'fn f[T: ord](a: T, b: T) -> bool {\n    return a < b\n}\nfn g[K: key](m: {K: int}) {\n}\nfn main() {\n}\n'
file 'fn f[T: eq](a: T, b: T) -> T {\n    return max(a, b)\n}\nfn main() {\n}\n' 'fn f[T: eq + ord](a: T, b: T) -> T {\n    return max(a, b)\n}\nfn main() {\n}\n'
file 'fn f[T: Ordd](a: T) -> T {\n    return a\n}\nfn main() {\n}\n' 'fn f[T: ord](a: T) -> T {\n    return a\n}\nfn main() {\n}\n'
file 'struct P<A, B> {\n    a: A\n    b: B\n}\nfn f(p: P<int, List<str>>, m: HashMap<str, Vec<Vec<int>>>) -> Option<Vec<str>> {\n    return none\n}\nfn main() {\n}\n' 'struct P[A, B] {\n    a: A\n    b: B\n}\nfn f(p: P[int, [str]], m: {str: [[int]]}) -> [str]? {\n    return none\n}\nfn main() {\n}\n'
file 'fn f(a: list[int], b: dict[str, list[f64]]) -> Optional[str] {\n    return none\n}\nfn main() {\n}\n' 'fn f(a: [int], b: {str: [f64]}) -> str? {\n    return none\n}\nfn main() {\n}\n'
file 'fn f(x: int) -> int {\n    return x\n}\nfn main() {\n    print(f[int](1))\n}\n' 'fn f(x: int) -> int {\n    return x\n}\nfn main() {\n    print(f(1))\n}\n'
bad_file 'fn f[T]() -> [T] {\n    let x: [T] = []\n    return x\n}\nfn main() {\n    let x = f()\n}' FDG0016 'the arguments do not tell what `T` of `f` is; write it: f[int](...)'
# `[]`, `{}` and `none` wait for the other arguments and the result; where nothing tells, one error says what to write
bad_file 'fn f[T](a: [T]) -> T? {\n    return none\n}\nfn main() {\n    let x = f([])\n}' FDG0016 'the arguments do not tell what `T` of `f` is; write it: f[int](...)'
bad_file 'fn f[T, U](a: [T], g: fn(T) -> U) -> [U] {\n    return map(a, g)\n}\nfn main() {\n    let x: [str] = f([], x => "a")\n}' FDG0016 'the arguments do not tell what `T` of `f` is; write it: f[int, str](...)'
bad_file 'struct S[T] {\n    a: [T]\n    n: int\n}\nfn main() {\n    let s = S { a: [], n: 1 }\n}' FDG0016 'the fields do not tell what `T` of `S` is; write it: S[int] { ... }'
# the error of a T!E as a type parameter
bad_file 'fn f[T, E](x: T) -> T!E {\n    return x\n}\nfn main() {\n    let x = f(3)\n}' FDG0016 'the arguments do not tell what `E` of `f` is; write it: f[int, str](...)'
bad_file 'fn f[T, E](x: T!E, d: T) -> T {\n    return x ?? d\n}\nfn main() {\n    print(f[int, int](3, 4))\n}' FDG0016 '`E` of `f` is the error of a `T!E`, so it must be an enum or str; int is not'
bad_file 'fn f[T, E](x: T, e: E) -> T!E {\n    fail(e)\n}\nfn main() {\n    print(f(3, 4) ?? 1)\n}' FDG0016 '`E` of `f` is the error of a `T!E`, so it must be an enum or str; int is not'
bad_file 'fn f[T, E](x: T) -> T!E {\n    fail("no")\n}\nfn main() {\n}' FDG0006 'the error must be E, found str'
# a wrong field in a literal that has to tell the type parameter
bad_file 'struct Pair[A] {\n    first: A\n    b: int\n}\nfn main() {\n    let p = Pair { a: "x", b: 1 }\n}' FDG0005 'Pair has no field `a`'
file 'struct Pair[A] {\n    first: A\n    b: int\n}\nfn main() {\n    let p = Pair { firstt: "x", b: 1 }\n}\n' 'struct Pair[A] {\n    first: A\n    b: int\n}\nfn main() {\n    let p = Pair { first: "x", b: 1 }\n}\n'
bad_file 'struct P {\n    x: int\n}\nfn m[T: ord](a: T, b: T) -> T {\n    return a\n}\nfn main() {\n    let p = m(P { x: 1 }, P { x: 2 })\n}' FDG0016 '`T` of `m` must be ord (numbers and str); P is not'
bad_file 'fn first[T](a: [T]) -> T? {\n    return none\n}\nfn main() {\n    let a: [int?] = []\n    let x = first(a)\n}' FDG0006 'int? cannot be wrapped again; use an enum of your own, in the types of first[int?]'
bad_file 'fn f[T](x: T, n: int) -> int {\n    if n == 0 {\n        return 0\n    }\n    return f([x], n - 1)\n}\nfn main() {\n    print(f(1, 3))\n}' FDG0016 'calls itself with ever larger types'
bad_file 'struct N[T] {\n    x: N[[T]]?\n}\nfn main() {\n    let n: N[int] = N { x: none }\n}' FDG0016 'holds itself with ever larger types'
# a generic function as a value, with a wrong type in it
bad_file 'fn same[T](x: T) -> Itm {\n    return x\n}\nfn main() {\n    let f: fn(int) -> int = same\n}' FDG0005 'unknown type `Itm`'
# no lanes of a matrix column whose number is computed
bad_file 'fn main() {\n    var m = mat3(vec3(1.0), vec3(2.0), vec3(3.0))\n    let i = len(args())\n    m[i].x2 += 2.0\n    print(m[0].x)\n}' FDG0005 'a vec3 has no `x2`; its lanes are x, y, z'
bad_file 'fn main() {\n    var m = mat3(vec3(1.0), vec3(2.0), vec3(3.0))\n    let i = len(args())\n    m[i].zw += vec2(1.0, 2.0)\n    print(m[0].x)\n}' FDG0005 'a vec3 has no `zw`; its lanes are x, y, z'
# a struct that holds itself, next to a shader: it overflowed the stack; it is right as long as no shader uses it
bad_file 'struct P {\n    a: f32\n    next: P\n}\n@compute(1)\nfn cs(ps: [P], out: [float]) {\n    out[0] = ps[0].a\n}\nfn main() {\n}' FDG0014 'cannot be in a GPU buffer'
printf 'struct N {\n    a: int\n    next: N?\n    same: N\n}\n@fragment\nfn fs(@builtin(position) p: vec4) -> vec4 {\n    return p\n}\nfn main() {\n}\n' > n.fdg
out=$("$fledge" check n.fdg 2>&1)
[ "$out" = '{"ok":true}' ] || { echo "FAIL a struct that holds itself next to a shader: $out"; bad=1; }
# more than 2000 instances, and a chain of 60 functions with a short way to its middle: right, no type gets larger
{
    for k in $(seq 0 39); do printf 'struct Q%d {\n    n: int\n}\n' $k; done
    for k in $(seq 0 50); do printf 'fn u%d[T](x: T) -> int {\n    return len([x]) * %d\n}\n' $k $k; done
    printf 'fn w0[T](x: T) -> int {\n    return mid(x) + w1(x)\n}\nfn mid[T](x: T) -> int {\n    return w30(x)\n}\nfn w60[T](x: T) -> int {\n    return 1\n}\n'
    for k in $(seq 1 59); do printf 'fn w%d[T](x: T) -> int {\n    return w%d(x) + 1\n}\n' $k $((k + 1)); done
    printf 'fn main() {\n    var n = 0\n'
    for q in $(seq 0 39); do printf '    let q%d = Q%d { n: 1 }\n' $q $q; for k in $(seq 0 50); do printf '    n += u%d(q%d)\n' $k $q; done; done
    printf '    print(n, w0(1))\n}\n'
} > n.fdg
out=$("$fledge" run n.fdg 2>&1)
[ "$out" = '51000 91' ] || { echo "FAIL generics with many instances: $(echo "$out" | head -c 300)"; bad=1; }
# also when each of them makes two, or types of twice the size: the first one ends it
bad_file 'fn f[T](x: T, n: int) -> int {\n    if n == 0 {\n        return 0\n    }\n    return f([x], n - 1) + f({1: x}, n - 1)\n}\nfn main() {\n    print(f(1, 3))\n}' FDG0016 'calls itself with ever larger types'
bad_file 'struct P[A, B] {\n    a: A\n    b: B\n}\nfn f[A, B](x: A, y: B, n: int) -> int {\n    if n == 0 {\n        return 0\n    }\n    return f(P { a: x, b: y }, P { a: y, b: x }, n - 1)\n}\nfn main() {\n    print(f(1, "a", 3))\n}' FDG0016 'calls itself with ever larger types'
bad_file 'struct N[T] {\n    l: N[[T]]?\n    r: N[{int: T}]?\n}\nfn main() {\n    let n: N[int] = N { l: none, r: none }\n}' FDG0016 'holds itself with ever larger types'
bad_file 'struct N[A, B] {\n    next: N[[A], N[B, A]]?\n}\nfn main() {\n    let n: N[int, str] = N { next: none }\n}' FDG0016 'holds itself with ever larger types'
bad_file 'fn f[T](x: T) -> T {\n    return x\n}\nfn main() {\n    print(f[int, str](1))\n}' FDG0016 '`f` takes 1 type argument(s): f[T], got 2'
bad_file 'struct P[A, B] {\n    a: A\n    b: B\n}\nfn f(p: P[int]) {\n}' FDG0016 '`P` takes 2 type argument(s): P[A, B], got 1'
bad_file 'fn f[T](x: T) -> T {\n    return x\n}\nfn main() {\n    let g = f\n}' FDG0016 '`f` is generic, so it is no value by itself; call it in an inline function: (x) => f(x)'
bad_file 'fn f[T](x: T) {\n    let y: int = x\n}' FDG0006 '`y` must be int, found T'
bad_file 'fn f[T](x: T) -> T {\n    return x %% x\n}' FDG0006 '`%` works on integers only, and T may be another type'
bad_file 'fn f[T: num](a: [T]) -> T {\n    return sum(a)\n}' FDG0006 '`sum` of [T] can be another type than T'
bad_file 'fn f[T](x: T) {\n}\nfn f(x: int) {\n}' FDG0004 'function `f` is already defined'
# a runtime error inside an instance is the same in all modes
printf 'fn at[T](a: [T], i: int) -> T {\n    return a[i]\n}\nfn main() {\n    print(at(["a"], 0))\n    print(at([1, 2], len(args()) + 2))\n}\n' > r.fdg
want='{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 2 is out of range for length 2","at":"2"}}'
"$fledge" build r.fdg -o fast > /dev/null; "$fledge" build --release r.fdg -o release > /dev/null
for c in "$fledge run r.fdg" "$fledge run --interpret r.fdg" ./fast ./release; do
    got=$($c 2>&1); [ $? = 101 ] && [ "$got" = "a
$want" ] || { echo "FAIL $c: generic runtime error: $got"; bad=1; }
done
exit $bad
