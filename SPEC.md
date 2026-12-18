# Fledge 1.0 language reference

Fledge is a small, statically typed, compiled language meant to be written by AI agents.
This file is the whole language: what is not described here does not exist.

## Workflow

```
fledge check file.fdg    # JSON: every error, with a ready fix where one is obvious
fledge fix file.fdg      # apply those fixes to the file
fledge fmt file.fdg      # indent with tabs, one per block level
fledge test file.fdg     # JSON: counts and the failing tests; --all lists every test
fledge run file.fdg a b  # run main; a and b go to the program
fledge file.fdg a b      # the same; a file may start with the line #!/usr/bin/env fledge
fledge eval 'len("ab")'  # print the value of the last statement; `fledge repl` keeps definitions
fledge watch file.fdg test  # run again whenever a file of the program changes
fledge run --interpret file.fdg  # no machine code: an interpreter; also for test, eval, repl, watch
fledge build file.fdg -o app     # a native program; --release: optimised through C (needs clang or gcc)
fledge spec errors               # a page: a topic of this file, a module (json) or a code (FDG0005)
fledge explain FDG0005           # a code: meaning, wrong and right example; `fledge check F | fledge explain`
```

Exit codes: 0 success, 1 errors or failed tests, 2 wrong usage or a command that failed (FDG0000), 101 runtime error.
More in `fledge spec tools`; what stays the same in 1.x: `fledge spec stability`.
Editors: `fledge lsp` is a language server; VS Code extension and TextMate grammar in editors/, see spec/editors.md.
Debugging: `fledge run --trace` lists the calls of a runtime error; `fledge build -g` is for lldb/gdb; `fledge dap` for editors. See spec/debugging.md.
C programs run Fledge code with libfledge: spec/embedding.md.
Coming from another language: `fledge spec from-python`, also `from-js`, `from-rust`, `from-go`, `from-csharp`, `from-java` (Kotlin), `from-c` (C++), `from-lua`, `from-php`, `from-swift`, `from-ruby`.
WebAssembly (experimental): `fledge build --target wasm32-wasi` or `wasm32-browser FILE`; see spec/wasm.md.

## Program

A file has `fn`, `struct`, `enum`, `const` and `test` items in any order. `main` takes nothing and returns nothing.

```
const TAX = 0.2             // numbers, str, bool only; for a map or array write a fn that returns it

struct Item {
	name: str
	price: f64
}

fn total(items: [Item]) -> f64 {
	var sum = 0.0
	for x in items {
		sum += x.price
	}
	return sum * (1.0 + TAX)
}

test "total adds prices" {
	assert total([Item { name: "tea", price: 1.5 }, Item { name: "jam", price: 3.5 }]) == 6.0
}

fn main() {
	print("total: " + str(total([])))
}
```

Comments start with `//`. There are no semicolons: a statement ends at the line break.
To go on in the next line, end with an operator, start it with `.`, or be inside `( )`, `[ ]` or a literal's `{ }`.
Keywords: `fn struct test let var if else while for in return break continue assert true false match`.
`enum const use extern link parallel spawn lock` are special only where they start an item or statement.
Spaces around operators are optional; leaving them out saves tokens: `x=a+b*2`.

A `const` is a literal or an expression of literals, operators and earlier constants; `const N: long = 5` gives a type.
Module-level `var x = 0` and `let t = make()` are globals, set once before `main` and each test: spec/globals.md (EXPERIMENTAL).
`target.os`, `feature("gpu")` and a top-level `if` on them: spec/conditional.md (EXPERIMENTAL).

## Several files

`use shapes` at the top of a file gives it the items of shapes.fdg: `shapes.area(x)`, `shapes.Circle(1.0)`, `[shapes.Shape]`.
`use net/http` gives the name `http`, `use net/http as web` the name `web`. Paths always start in the folder of the main file. Files may use each other.
Without such a file, `use json` gives the standard module json; `fledge spec json` prints its page. C functions: `extern fn` and `link`, see `fledge spec c`.
Packages from git (EXPERIMENTAL): `fledge add URL`, then `use NAME`; `fledge spec packages`.
`allow net:api.example.com, read:./data` at the top of the main file limits what the program may do (EXPERIMENTAL): `fledge spec permissions`.
GPU shaders, vectors and matrices (`vec3`, `mat4`, `@compute(64) fn`): `fledge spec shaders`.
Sets, deques, heaps, sorted maps, counters and LRU caches: `use collections`, `fledge spec collections`; built-ins such as `len(s)` and `push(d, x)` work on them.
Property tests (EXPERIMENTAL): `use prop`, then `let xs = prop.any([int])` in a `test`, which then runs 100 times and shrinks a failing case: `fledge spec prop`.

- Names beginning with `_`, also fields, are private to their file.
- Commands take the main file; `fix` and `test` then cover all files.
- `fledge outline shapes.fdg` prints its headers: read this instead of the file. `fledge outline --calls shapes.area main.fdg` lists all uses.

## Types

| Type | Meaning |
|---|---|
| `int` | 32-bit signed integer; overflow of `+ - *` stops the program (FDG1017) |
| `long`, `u64` | 64-bit signed and unsigned integer; wrap on overflow |
| `i128`, `u128` | 128-bit integers; wrap. Int, long and u64 become an i128 where one is expected, u64 also a u128; others need `i128(x)`, `u128(x)`. Not for map keys, ranges, `match`, `unique` or keys of `sort_by` |
| `f64`, `f32` | 64-bit and 32-bit floating point; f32 with f32 gives f32, mixing with f64 needs a conversion. See spec/numbers.md |
| `bool` | `true` or `false` |
| `str` | immutable bytes, normally UTF-8 |
| `ptr` | a C pointer, only for `extern fn` |
| `[T]` | growable array |
| `{K: V}` | map; `K` is `int`, `long`, `u64`, `str` or an enum without values |
| `Name` | a struct or enum |
| `T?`, `T!`, `T!E` | a T or `none`; a T or an error, which is a str or your enum E. See spec/errors.md |
| `fn(int, str) -> bool` | a function value; `fn(int)` gives nothing. See spec/functions.md |

- Compact data: array items, fields, and values of maps and enums can also be `i8 i16 u8 u16 u32`, as in `[u8]`. Reading one gives an int, for `u32` a long; storing checks the range (FDG1017).
- Synonyms: `float` = f32, `double` = f64, `i32` = int, `i64` = long, `byte` = u8, `sbyte` = i8, `short` = i16, `ushort` = u16, `uint` = u32, `ulong` = u64; `float double i32 i64 ulong` also as conversions: `float(x)`.
- An int becomes a long where one is expected or the other side is a long. The whole calculation is then done as a long: `let x: long = a * b`. Use long for sums, products, times and file sizes that can pass 2 billion.
- A T becomes a `T?` or `T!` where one is expected; no other implicit conversions. Convert with `int(x)`, `long(x)`, `u64(x)`, `f64(x)`, `f32(x)`, `str(x)`; a whole array with `let b: [u8] = map(a, x => x)`.
- Integer literals take the expected type, else int, or long if they need it; also `0xFF`, `0b1010`. Float literals need a dot or exponent: `2.0`, `1e9`; they take the expected type, else f64. Underscores are allowed: `1_000_000`.
- `'a'` is the byte of an ASCII character, as int: `'a' == 97`. Escapes: `\n \t \r \0 \\ \' \"`; in strings the same without `\'`.
- Strings as in C#: `"{x}"` is plain text; `$"n = {n}, next {f(n) + 1}"` puts values in (`{{` `}}` are braces there); `@"C:\dir\d+"` has no escapes, `""` is a quote, it may span lines; `$@"..."` is both. No format specs (`{n:02}`, `{s,-5}`) or padding. See spec/strings.md.
- Arrays, maps, structs and enums are shared: `let b = a` makes a second name for the same data.
  Small structs that are never changed are kept as values by the compilers (spec/values.md); results are the same.
- An empty array or map needs a type: `let xs: [int] = []`, `let m: {str: int} = {}`.

## Statements

```
let x = 1                  // cannot be reassigned
var y: int = 2             // can be reassigned
y = 3
y += 1                     // also -= *= /= %= &= |= ^= <<= >>=
items[0] = 5               // allowed even when items is declared with let
point.x = 1.5              // same for fields
m["a"] = 1                 // adds the key or replaces its value
if a < b { ... } else if a == b { ... } else { ... }
while cond { ... }
for i in 0..n { ... }      // 0, 1, ..., n-1; i is read-only, and a long if n is
for x in items { ... }     // items of an array, also those pushed meanwhile; or bytes of a str
break
continue
return value               // always explicit
assert x == 4              // stops with both values if false
if let v = f() { ... } else e { ... }  // v: value of a T? or T!; e: the error (str, or your E); `if let _ = f()` for `-> !`
fail("bad input")          // returns the error from a function that returns T! (or `-> !`)
let n = f()? + (g() ?? 0)  // ?: else return its none or error; ??: else the right side
```

- Parameters and loop variables are read-only. Copy into a `var` to change them.
- `if` is a statement, not a value. A block may be on one line: `if x { return 1 }`.
- A name may be reused in an inner block, not twice in the same block.
- Only calls can stand alone as a statement.
- A struct or map literal in an `if`, `while`, `for` or `match` header must be in `( )`.

## Enums and match

```
enum Expr { Num(int), Add(Expr, Expr), Nil }  // or one per line, without commas
const STAR = '*'
let e = Add(Num(1), Nil)
match e {
	Num(n) => print(n)     // one statement or a block
	Add(a, _) => { print("add") }
	Nil => {}
}
let c = read_input()[0]
let kind = match c {       // a value only after `=` or `return`; each arm is an expression
	'+' | '-' | STAR => 1  // literals and constants of an integer, str or bool
	0 => return            // or leaves with return, break, continue or exit, also in { }
	_ => 2                 // everything else
}
```

- A match must cover every case. Patterns have no nesting, conditions or ranges. Arms on one line are separated by `,`.
- `break` and `continue` in a match act on the loop around it.
- Write `Expr.Nil` if another enum also has `Nil` and the context gives no type, or if a variable, constant, function or built-in has that name. Patterns never need it.
- An enum without any values also works with `==`, `contains`, `unique`, as a map key, and with `str` and `print`, which give the variant's name.

## Operators, loosest first

`||`, `&&`, comparisons `== != < <= > >=`, `??`, `|`, `^`, `&`, `<< >>`, `+ -`, `* / %`, unary `- ! ~`

- Both sides must have the same type, except int with long. A shift takes any int or long on the right.
- `+` also joins strings. `==` and `!=` work on numbers, bool and str, not on arrays, maps, structs or enums with values.
- `< <= > >=` work on numbers and str (by bytes). `% & | ^ << >> ~` work on integers only.
- Integer `/` rounds towards zero; `%` takes the sign of the left side.
- `&&` and `||` skip the right side when the left side decides. Everything else runs left to right.
- Shifts use the low 5 bits of the right side, 6 for long and u64, 7 for i128 and u128.
- Comparisons do not chain.

## Built-in functions

| Call | Result |
|---|---|
| `print(x)` | writes a number, bool or str and a line break |
| `str(x)` | text of a number, bool or str; of a `[u8]`, a str of those bytes |
| `int(x)` | long or u64 (FDG1017 if too large), f64 (rounds towards zero, limited to the int range) or decimal str to int |
| `long(x)`, `u64(x)` | the same; between each other they keep the bits: `u64(-1)` is the largest u64 |
| `f64(x)`, `f32(x)` | any number or decimal str to f64 or f32 |
| `is_int(s)`, `is_long(s)`, `is_f64(s)` | whether `int(s)`, `long(s)`, `f64(s)` accept it; outer whitespace is fine |
| `len(x)` | items in an array, keys in a map, or bytes in a str; an int |
| `push(a, x)` | adds to the end |
| `pop(a)` | removes and returns the last item |
| `insert(a, i, x)`, `remove(a, i)` | puts x at index i (0 to len), moving later items; removes and returns item i |
| `array(n, x)` | new array with n copies of x (a struct or array x is shared, not copied) |
| `x[a..b]` | new array of items a to b-1, or str of those bytes; `x[a..]` to the end, `x[..b]` from 0; also `slice(x, a, b)` |
| `s[i]` | byte of a str, as int |
| `chr(n)` | one-byte str |
| `split(s, sep)` | [str]; `split("", ",")` is `[""]`; `sep` must not be empty |
| `join(parts, sep)` | one str from a [str] |
| `find(x, y)` | first position of `y` in `x` (str, or array as for `contains`), or -1 |
| `contains(x, y)` | whether `y` is in `x`: part of a str, or item of an array of numbers, bool or str |
| `replace(s, from, to)` | every `from` replaced; `from` must not be empty |
| `trim(s)`, `upper(s)`, `lower(s)` | without outer whitespace; ASCII letters in that case |
| `starts_with(s, p)`, `ends_with(s, p)` | bool |
| `abs(x)`, `min(a, b)`, `max(a, b)` | a number of the same type |
| `min(a)`, `max(a)`, `sum(a)` | of an array of numbers; min and max need an item; the sum of ints is a long |
| `sqrt(x)`, `floor(x)` | f64 to f64, f32 to f32 |
| `range(a, b)` | [int] from a to b-1 |
| `sort(a)` | sorts numbers (NaN last) or str in place, ascending |
| `reverse(a)` | in place |
| `unique(a)` | new array without repeated items, for integers and str |
| `copy(x)` | new array or map with the same items (not copies of them) |
| `hash(x)` | long hash of an int, long, u64, str or enum without values; the same in every run and mode |
| `args()` | program arguments as `[str]`, without the program name |
| `read_input()` | all of standard input as str |
| `read_file(path)` | whole file as str |
| `write_file(path, s)` | creates or replaces a file; a failure stops the program (FDG1014), `fs.write` returns it as an error |
| `file_exists(path)` | bool; false for a directory |
| `exit(code)` | ends the program with code 0 to 255 (others give 255); fails a test |
| `snap(name, x)` | fails if the text of x differs from snapshot `name` in `__snapshots__/`; see spec/tools.md (experimental) |

Maps: `let m = {"a": 1, "b": 2}`

| Call | Result |
|---|---|
| `m[k]` | the value; a missing key is a runtime error, also in `m[k] += 1` |
| `has(m, k)` | bool |
| `get(m, k, default)` | the value, or `default` when the key is missing (it is not added) |
| `remove(m, k)` | removes the key if it is there |
| `keys(m)` | new array of the keys, in the order they were added; loop with `for k in keys(m)` |

These take a function `f`, written inline as `x => value` or `(x, y) => value`, the name of one of yours, or a variable of a fn type:

| Call | Result |
|---|---|
| `map(a, f)` | new array of `f(x)` for each item x |
| `filter(a, f)` | new array of the items for which `f` gives true |
| `any(a, f)`, `all(a, f)` | bool; stops at the first item that decides |
| `count(a, f)`, `sum(a, f)` | how many items give true; sum of the values, a long for ints |
| `sort_by(a, f)` | stable sort in place; `f` gives a number or str key per item, or takes two items and is true when the first comes first |

`sort_by(people, p => -p.age)`, `sum(filter(xs, x => x > low), x => x * rate)`

An inline function is one expression, may read all visible names, and here costs no more than a loop.
Elsewhere it is a value where a fn type is wanted: `let f: fn(int) -> int = x => x * k` copies `k` when `f` is made.
Release builds run long loops of this kind without side effects on all cores, and `sort` always does; results and errors stay the same.
`f` should not change the array in `sort_by`; elsewhere items it pushes are visited too, as in `for`.

A function of yours with the name of a built-in replaces it.

Generic functions and structs take types in `[ ]`: `fn first[T](a: [T]) -> T?`, `struct Pair[A, B]`, `fn top[T: ord]`; see spec/generics.md.
Experimental contracts: `fn isqrt(n: int) -> int requires n >= 0 ensures result >= 0 {`, `invariant lo <= hi` in a struct; `fledge spec contracts`.
There are no methods, exceptions or macros.

## Errors

Codes: FDG0xxx compile errors, FDG1xxx runtime errors, FDG2xxx warnings. Source files end in `.fdg`.

| Code | Meaning |
|---|---|
| FDG0000 | the command itself failed (missing file, no main, no C compiler) |
| FDG0001 | invalid character, number, string or character literal |
| FDG0002 | syntax error, or a `const` that cannot be computed |
| FDG0003 | habit from another language (`;`, `let mut`, `s.trim()`, `null`); nearly always has a fix |
| FDG0004 | name defined twice |
| FDG0005 | unknown name, type, field or function |
| FDG0006 | wrong type or number of arguments |
| FDG0007 | assignment to something read-only |
| FDG0008 | missing `return`, unused value, misplaced `break`, missing or unreachable case in `match` |
| FDG0009 | a C library, C file or C function of `link` or `extern fn` is missing |
| FDG0010 | a literal argument that its module rejects, such as a regex pattern |
| FDG0011 | `parallel` code that changes data another thread may read (fix: a slot `out[i] = ...`, a `long` sum); see spec/concurrency.md |
| FDG0012 | misuse of `spawn`, `parallel`, channels or locks, or a `ptr` or function value sent to another thread |
| FDG0013 | code that cannot run on the GPU in a shader function; FDG0014 a buffer struct whose layout differs between GPU targets; FDG0015 a wrong shader attribute or entry point |
| FDG0016 | a type argument of a generic that lacks a constraint, or that cannot be inferred; see spec/generics.md |
| FDG0017 | a module, `link` library or `spawn` that the build target lacks (wasm32); see spec/wasm.md |
| FDG0018 | a use of something that needs a capability the program does not `allow` (spec/permissions.md) |
| FDG0020 | a global read before it is set; see spec/globals.md |
| FDG0021 | an unknown `target.` name, or a top-level `if` on other names; see spec/conditional.md |

Runtime errors stop the program, or fail the current test:
FDG1001 index out of range, FDG1002 division by zero, FDG1003 division overflow, FDG1004 pop from empty array,
FDG1005 bad array size, FDG1006 bad slice, FDG1007 bad chr, FDG1008 failed assert, FDG1009 stack overflow,
FDG1010 out of memory, FDG1011 missing map key, FDG1012 empty `sep` in `split` or `from` in `replace`, FDG1013 `min` or `max` of an empty array, FDG1014 file or input error,
FDG1015 text is not a number or out of range, FDG1016 `exit` in a test, FDG1017 int overflow or number too large for its type,
FDG1018 error not handled in `main` or a test, FDG1019 `send` on or `close` of a closed channel, FDG1020 deadlock, FDG1021 no more threads for `spawn`, FDG1022 a value differs from its snapshot (spec/tools.md), FDG1027 a path, host or variable that the program does not `allow`,
FDG1028 a false `requires`, `ensures` or `invariant` (experimental).
Warnings (in `"warnings"` of the JSON; the program still runs): FDG2001 a file of the program hides the standard module of its name; FDG2002 a plain string holds `{name}` of a variable (fix: `$"..."`); FDG2003 a literal has more digits than an f32 keeps; FDG2005 an int sum that a loop with literal bounds takes past 32 bits (fix: `: long`).

## Limits of version 1.0

Memory is freed without a collector or pauses, by regions: a loop round frees what it made when the rest is only stored into older data (then moved there), and a function that returns a number frees what it made (spec/memory.md). A value replaced in such data is freed when that loop made it. Other memory stays until an outer region or the program ends. Arrays and strings hold at most 2147483647 items (FDG1010). Threads: `parallel`, `spawn`, channels, `mutex` and `atomic` (spec/concurrency.md); network through modules (`fledge spec http`). Tested on Linux x86-64 and arm64, macOS arm64 and Windows x64.
Endless recursion is FDG1009, except in release builds, where it may become an endless loop.
