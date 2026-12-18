# From Ruby to Fledge

Static types, `{ }` blocks, explicit `return`; no classes, symbols or blocks.

| Ruby | Fledge |
|---|---|
| `Integer`, `Float` | `int` (32-bit; overflow stops), `long`, `f64` |
| `{"a" => 1}`, `{}` | `{"a": 1}`; empty: `let m: {str: int} = {}` |
| `nil`, `x \|\| default` | `int?`, `return none`, `lookup(s) ?? 0` |
| `raise`, `begin`/`rescue` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `def f(a) ... end` | `fn f(a: int) -> int { return a }`: types and `return` are required |
| `xs.each`, `each_with_index` | `for v in xs { }`, `for i in 0..len(xs) { show(xs[i]) }` |
| `h.each do \|k, v\|` | `for k in keys(m) { show(m[k]) }` |
| `map`, `select`, `sort_by` | `map(xs, v => v * 2)`, `filter(xs, v => v > 1)`, `sort_by(ps, q => q.x)` |
| `xs << x`, `h.fetch(k, 0)`, `h.key?(k)` | `push(xs, 4)`, `get(m, "a", 0)`, `has(m, "a")` |
| class, `Struct.new` | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `:sym` | `enum Color { Red, Green }` |
| `case`/`when` | `match n { 1 => show(1), _ => show(2) }` |
| `Thread.new` | `let t = spawn work(5)`, `wait(t)` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `let q = s.upcase`, `s.to_i`, `n.to_s`, `xs.size` | `upper(s)`, `int(s)`, `str(n)`, `len(xs)` | yes |
| `let q = ok ? 1 : 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `print(n, s)` | `print($"{n} {s}")` | yes |
| `let q: int? = nil` | `let q: int? = none` | yes |
| `xs.each { \|v\| show(v) }` | `for v in xs { show(v) }` | no |
| `unless ok { }` | `if !ok { }` | no |

`"#{n}"` is plain text (warning FDG2002, fixed to `$"{n}"`).
