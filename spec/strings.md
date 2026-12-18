# Strings

A `str` is immutable bytes, normally UTF-8. `len(s)` counts bytes, `s[i]` is a byte as int, `s[a..b]` is a new str
of bytes a to b-1 (`s[a..]` to the end, `s[..b]` from 0). Bytes outside 0 to `len(s)` stop the program (FDG1006).

## Values in strings

```
let name = "Ann"
let n = 3
print("{name} has {n} items, {n * 2} after doubling")   // Ann has 3 items, 6 after doubling
print("total: {sum(prices)}, ok: {len(xs) > 0}")
print("{{braces}} and \$")                               // {braces} and $
```

- Between `{` and `}` stands any expression. Its value is put in as `str(value)` would give it: int, long, u64,
  i128, u128, float, bool, str, or an enum without values. Arrays, maps, structs and functions are an error
  (FDG0006); for a `[str]` write `{join(items, ", ")}`.
- `{{` is `{` and `}}` is `}`. A lone `{` or `}` is an error (FDG0001) with a fix that doubles it.
- A value must not start with a string literal: `"{" + x + "}"` is an error with the fix `"{{" + x + "}}"`.
- A value must not start with a digit either: `"\\d{4}"` is an error with the fix `"\\d{{4}}"`, as a regex needs.
  Templates and regex replacements in string literals double their braces: `"{{{{name}}}}"`, `"${{1}}"`.
- Strings in a value may hold values of their own: `"<{upper("n{n}")}>"`.
- The string is built once, like `a + str(x) + b`; `s += "{i},"` in a loop grows `s` in place.
- A string with values is not a constant and not a `match` pattern.

## Habits from other languages

`fledge fix` rewrites these (FDG0003):

| Written | Becomes |
|---|---|
| `f"n = {n}"`, `$"n = {n}"`, `"n = ${n}"`, `"n = \(n)"` | `"n = {n}"` |
| `format!("{} and {:?}", a, b)` | `"{a} and {b}"` |
| `println!("n = {}", n)` | `print("n = {n}")` |
| `"n = {}".format(n)` | `"n = {n}"` |
| `s[1:3]`, `s.slice(1, 3)`, `s.substring(1, 3)` | `s[1..3]` |

`{}` without a value is an error with the fix `{{}}`. Text in braces that cannot be a value, such as JSON in
`"{\"a\": 1}"`, gets the fix `"{{\"a\": 1}}"`. There are no format widths or precisions.
