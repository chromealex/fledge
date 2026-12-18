# Strings

A `str` is immutable bytes, normally UTF-8. `len(s)` counts bytes, `s[i]` is a byte as int, `s[a..b]` is a new str
of bytes a to b-1 (`s[a..]` to the end, `s[..b]` from 0). An index outside the str stops the program (FDG1001), a slice outside it too (FDG1006).

## Literals, as in C#

| Literal | Meaning |
|---|---|
| `"a {b} \n"` | plain text with escapes `\n \t \r \0 \" \\`; braces are just braces |
| `$"n = {n}"` | values in braces go into the text; `{{` and `}}` are braces |
| `@"C:\dir\d+"` | verbatim: no escapes, `""` is a quote, the text may span lines |
| `$@"..."`, `@$"..."` | verbatim with values |

```
let name = "Ann"
let n = 3
let prices = [1.5, 2.0]
let xs = [1]
let title = "News"
print($"{name} has {n} items, {n * 2} after doubling")   // Ann has 3 items, 6 after doubling
print($"total: {sum(prices)}, ok: {len(xs) > 0}")
print("{braces} and ${dollars}")                          // {braces} and ${dollars}
let re = @"(\d{4})-(\d\d)"                                // a regex without doubled backslashes
let page = $@"<h1>{title}</h1>
<p class=""note"">{{static}}</p>"
```

- Between `{` and `}` of a `$` string stands any expression. Its value is put in as `str(value)` would give it:
  int, long, u64, i128, u128, f64, bool, str, or an enum without values. Arrays, maps, structs and functions
  are an error (FDG0006); for a `[str]` write `{join(items, ", ")}`.
- In a `$` string a lone `{` or `}` is an error (FDG0001), and so is text in braces that is no value, such as
  JSON: `fledge fix` makes `$"{\"a\": 1}"` into `$"{{\"a\": 1}}"`. `{}` alone is an error too.
- A value stays on one line and may hold strings of its own: `$"<{upper($"n{n}")}>"`.
- The string is built once, like `a + str(x) + b`; `s += $"{i},"` in a loop grows `s` in place.
- A `$` string with values is not a constant and not a `match` pattern.
- A plain string that holds `{name}` or `${name}`, where name is a variable in scope, gets warning FDG2002 with
  the fix `$"...{name}..."`. Other braces, such as templates `"{{title}}"`, regexes `"x{2,3}"` and replacements
  `"${1}"`, stay without a warning.

## Habits from other languages

`fledge fix` rewrites these (FDG0003; an unknown escape is FDG0001):

| Written | Becomes |
|---|---|
| `f"n = {n}"`, `` `n = ${n}` ``, `"n = \(n)"` | `$"n = {n}"` |
| `r"\d+"` | `@"\d+"` |
| `"\d+"` (an unknown escape) | `@"\d+"` |
| `format!("{} and {:?}", a, b)` | `$"{a} and {b}"` |
| `println!("n = {}", n)` | `print($"n = {n}")` |
| `"n = {}".format(n)` | `$"n = {n}"` |
| `s[1:3]`, `s.slice(1, 3)`, `s.substring(1, 3)` | `s[1..3]` |

There are no format widths or precisions.
