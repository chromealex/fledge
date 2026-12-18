# From Lua to Fledge

Static types, `{ }` blocks, arrays from 0, and separate arrays, maps and structs.

| Lua | Fledge |
|---|---|
| numbers | `int` (32-bit; `7 / 2` is 3), `long`, `f64` |
| `local x = 1` | `let x = 1` (fixed), `var x = 1` |
| `nil` | `int?` and `return none`; `lookup(s) ?? 0` |
| table as array, `t[1]` | `[int]` from 0: `xs[0]`, `len(xs)` |
| table as map or record | `{str: int}`, or a struct `Point { x: 1.0, y: 2.0 }` |
| `..`, `and`, `or`, `not` | `s + "x"`, `&&`, `\|\|`, `!` |
| `for i = 1, n do ... end` | `for i in 0..n { }` |
| `for i, v in ipairs(t)` | `for i in 0..len(xs) { show(xs[i]) }` |
| `for k, v in pairs(t)` | `for k in keys(m) { show(m[k]) }` (insertion order) |
| `function f(a) ... end` | `fn f(a: int) -> int { return a }`: types are required |
| `error("x")`, `pcall(f)` | `fn f() -> int! { fail("x") }`; `if let v = parse(s) { } else e { }` |
| `string.sub(s, i, j)` | `s[1..3]`: from 0, end not included |
| `table.remove`, `table.sort` | `pop(xs)`, `sort(xs)` |
| coroutines | `let t = spawn work(5)`, `wait(t)`; channels |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `local q = 5`, `let q = n ~= 3` | `let q = 5`, `let q = n != 3` | yes |
| `print(n, s)` | `print($"{n} {s}")` | yes |
| `let q = tostring(n)`, `tonumber(s)`, `string.format("%d", n)` | `str(n)`, `f64(s)`, `$"{n}"` | yes |
| `table.insert(xs, 4)`, `table.concat(words, ",")` | `push(xs, 4)`, `join(words, ",")` | yes |
| `let q = ok and 1 or 2` | `let q = match ok { true => 1, false => 2 }` | no |
| `let q = s .. "x"` | `let q = s + "x"` | no |
| `let q = not ok`, `let q = #xs` | `let q = !ok`, `let q = len(xs)` | no |
