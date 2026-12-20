# From Python to Fledge

Static types, `{ }` blocks, no classes, exceptions, tuples, default or keyword arguments, or globals.

| Python | Fledge |
|---|---|
| `int`, `float` | `int` (32-bit; overflow stops), `long`, `f64` |
| `None`, `Optional[int]` | `return none`, `int?`; `lookup(s) ?? 0` |
| `raise`, `try`/`except` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `f"{n} items"` | `$"{n} items"` (plain `"{n}"` keeps braces) |
| `[[0] * 4 for _ in range(n)]`, `[P() for _ in range(n)]` | `map(range(0, n), i => array(4, 0))`, `map(range(0, n), i => Point { x: 0.0, y: 0.0 })` |
| `def f(a: int) -> int:` | `fn f(a: int) -> int { return a }` |
| `for k, v in d.items():` | `for k in keys(m) { print(m[k]) }` |
| `sorted(ps, key=lambda p: p.x)` | `sort_by(ps, q => q.x)` (in place) |
| class, method, `return a, b` | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `a ** b`, `round(x)` | `use math`, `math.pow(x, 2.0)`, `math.round(x)` |
| `len(s)`, `s[i]` | bytes: `len(s)`, `s[0]` is an int |
| generators, `for line in open(p)` | `use fs`, `let l = fs.lines(path)?`, `for line in l { show(len(line)) }`, `if fs.err(l)!="" { fail(fs.err(l)) }`; your own: fledge spec streams |
| threads | `let t = spawn work(5)`, `wait(t)`; `parallel for i in 0..n { show(i) }` |

`a // b` is `a` and a comment: integer `/` already rounds toward zero. `xs[-1]` stops: `xs[len(xs) - 1]`.

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `let q = 1 if ok else 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `print(n, s)` | `print($"{n} {s}")` | yes |
| `for i, w in enumerate(words) { }` | `for i in 0..len(words) { let w = words[i] }` | yes |
| `for i in range(n) { }`, `s.strip()`, `", ".join(words)`, `return None` | `for i in 0..n { }`, `trim(s)`, `join(words, ", ")`, `return none` | yes |
| `let q = [v * 2 for v in xs if v > 1]` | `let q = map(filter(xs, v => v > 1), v => v * 2)` | no |
| `let q = not ok`, `let q = "a" in m` | `let q = !ok`, `let q = has(m, "a")` | no |
