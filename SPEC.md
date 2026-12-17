# Fledge 0.1 language reference

Fledge is a small, statically typed, compiled language meant to be written by AI agents.
This file is the whole language. If something is not described here, it does not exist.

## Workflow

```
fledge check file.fledge    # JSON: every error, with a ready fix where one is obvious
fledge fix file.fledge      # apply those fixes to the file
fledge test file.fledge     # JSON: result of each test
fledge run file.fledge a b  # run main; a and b go to the program
```

Exit codes: 0 success, 1 errors or failed tests, 2 wrong usage, 101 runtime error.

## Program

One file, with `fn`, `struct` and `test` items in any order. `main` takes nothing and returns nothing.

```
struct Item {
    name: str
    price: float
}

fn total(items: [Item]) -> float {
    var sum = 0.0
    for i in 0..len(items) {
        sum += items[i].price
    }
    return sum
}

test "total adds prices" {
    assert total([Item { name: "tea", price: 1.5 }, Item { name: "jam", price: 2.0 }]) == 3.5
}

fn main() {
    print("total: " + str(total([])))
}
```

Comments start with `//`. There are no semicolons: a statement ends at the line break.
To continue on the next line, end the line with an operator, or be inside `( )` or `[ ]`.

## Types

| Type | Meaning |
|---|---|
| `int` | 64-bit signed integer; wraps on overflow |
| `float` | 64-bit floating point |
| `bool` | `true` or `false` |
| `str` | immutable bytes, normally UTF-8 |
| `[T]` | growable array |
| `Name` | a struct |

- No null and no implicit conversions. Convert with `int(x)`, `float(x)`, `str(x)`.
- Float literals need a dot or exponent: `2.0`, `1e9`. Underscores are allowed: `1_000_000`.
- Arrays and structs are shared: `let b = a` makes a second name for the same data.
- An empty array needs a type: `let xs: [int] = []`.

## Statements

```
let x = 1                  // cannot be reassigned
var y: int = 2             // can be reassigned
y = 3
y += 1                     // also -= *= /= %=
items[0] = 5               // allowed even when items is declared with let
point.x = 1.5              // same for fields
if a < b { ... } else if a == b { ... } else { ... }
while cond { ... }
for i in 0..n { ... }      // 0, 1, ..., n-1; i is read-only
break
continue
return value               // always explicit
assert x == 4              // stops with both values if false
```

- Parameters and loop variables are read-only. Copy into a `var` to change them.
- `if` is a statement, not a value.
- A name may be reused in an inner block, not twice in the same block.
- Only calls can stand alone as a statement.
- A struct literal in an `if`, `while` or `for` header must be in `( )`.

## Operators, loosest first

`||`, `&&`, comparisons `== != < <= > >=`, `|`, `^`, `&`, `<< >>`, `+ -`, `* / %`, unary `- !`

- Both sides must have the same type.
- `+` also joins strings. `==` and `!=` work on int, float, bool and str, not on arrays or structs.
- `< <= > >=` work on int and float. `% & | ^ << >>` work on int only.
- Integer `/` rounds towards zero; `%` takes the sign of the left side.
- `&&` and `||` skip the right side when the left side decides. Everything else runs left to right.
- Shifts use the low 6 bits of the right side.
- Comparisons do not chain.

## Built-in functions

| Call | Result |
|---|---|
| `print(x)` | writes an int, float, bool or str and a line break |
| `str(x)` | text of an int, float, bool or str |
| `int(x)` | float to int, rounding towards zero, limited to the int range; or decimal str to int |
| `float(x)` | int or decimal str to float |
| `is_int(s)`, `is_float(s)` | whether `int(s)`, `float(s)` accept this str; outer whitespace is fine |
| `len(x)` | items in an array, or bytes in a str |
| `push(a, x)` | adds to the end |
| `pop(a)` | removes and returns the last item |
| `array(n, x)` | new array with n copies of x (a struct or array x is shared, not copied) |
| `slice(s, a, b)` | bytes a to b-1 of a str |
| `s[i]` | byte of a str, as int |
| `chr(n)` | one-byte str |
| `sqrt(x)`, `floor(x)` | float to float |
| `args()` | program arguments as `[str]`, without the program name |
| `read_input()` | all of standard input as str |
| `read_file(path)` | whole file as str |
| `write_file(path, s)` | creates or replaces a file |
| `file_exists(path)` | bool; false for a directory |
| `exit(code)` | ends the program with code 0 to 255; fails a test |

There are no methods, closures, generics, modules, exceptions or macros.

## Errors

| Code | Meaning |
|---|---|
| E000 | the command itself failed (missing file, no main, no C compiler) |
| E001 | invalid character, number or string |
| E002 | syntax error |
| E003 | habit from another language (`;`, `let mut`); always has a fix |
| E004 | name defined twice |
| E005 | unknown name, type, field or function |
| E006 | wrong type or number of arguments |
| E007 | assignment to something read-only |
| E008 | missing `return`, unused value, misplaced `break` |

Runtime errors stop the program, or fail the current test:
R001 index out of range, R002 division by zero, R003 division overflow, R004 pop from empty array,
R005 bad array size, R006 bad slice, R007 bad chr, R008 failed assert, R009 stack overflow,
R010 out of memory, R014 file or input error, R015 text is not a number or out of range, R016 `exit` in a test.

## Limits of version 0.1

Memory is never freed before the program ends. There is no network access,
and a program is a single file. Only Linux has been tested.
Endless recursion is R009, except in release builds, where it may become an endless loop.
