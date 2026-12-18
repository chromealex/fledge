# From Swift to Fledge

Close to Swift: optionals, `if let`, `let`/`var`; no classes, protocols or methods.

| Swift | Fledge |
|---|---|
| `Int`, `Double` | `int` (32-bit; overflow stops), `long`, `f64` |
| `String`, `[Int]`, `[String: Int]` | `str`, `[int]`, `{str: int}` |
| `nil`, `??`, `if let` | `return none`, `lookup(s) ?? 0`, `if let v = lookup(s) { }` |
| `guard let v = o else { return nil }` | `let v = lookup(s)?` |
| `throws`, `try`, `do`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| argument labels | none: `work(3)` |
| `map`, `filter`, `reduce` | `map(xs, v => v * 2)`, `filter(xs, v => v > 1)`, `sum(xs)` |
| `sorted` | `sort_by(ps, q => q.x)` (in place) |
| `d[k] ?? 0` | `get(m, "a", 0)` |
| struct with methods, class, protocol | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `enum`, `switch` | `enum E { A(int), B }`, `match` |
| `async`, actors | `let t = spawn work(5)`, `wait(t)`, `lock mu as v { }` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `func f(_ a: Int) -> Int { return a }` | `fn f(a: int) -> int { return a }` | yes |
| `for i in 0..<n { }`, `for (i, w) in words.enumerated() { }` | `for i in 0..n { }`, `for i in 0..len(words) { let w = words[i] }` | yes |
| `let q = "\(n)"`, `let q: Int? = nil`, `let q = try parse(s)` | `$"{n}"`, `let q: int? = none`, `parse(s)?` | yes |
| `let q = s.uppercased()`, `s.hasPrefix("a")`, `xs.count` | `upper(s)`, `starts_with(s, "a")`, `len(xs)` | yes |
| `let q = ok ? 1 : 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `let q = xs.map { $0 * 2 }` | `let q = map(xs, v => v * 2)` | no |
| `guard ok else { return }` | `if !ok { return }` | no |
