# From Swift to Fledge

Like Swift without classes, protocols or methods, but structs, arrays and maps are shared: `var q = p` is the same struct (a `value struct` is copied). `match` is a value only after `=` or `return`.

| Swift | Fledge |
|---|---|
| `Int`, `Double` | `int` (32-bit; overflow stops), `long`, `f64` |
| `a &+ b`, `a &* b` | `unchecked(n+k)`, `unchecked { n *= 31 }` |
| `String`, `[Int]`, `[String: Int]` | `str`, `[int]`, `{str: int}` |
| `nil`, `??`, `if let` | `return none`, `lookup(s) ?? 0`, `if let v = lookup(s) { }` |
| `guard let v = o else { return nil }` | `let v = lookup(s)?` |
| `throws`, `try`, `do`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `map`, `filter`, `reduce` | `map(xs, v => v * 2)`, `filter(xs, v => v > 1)`, `sum(xs)` |
| `Array(repeating: Array(repeating: 0, count: 4), count: n)` | `map(range(0, n), i => array(4, 0))` |
| `sorted` | `sort_by(ps, q => q.x)` (in place) |
| struct with methods, class, protocol | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `struct` by value, `[P]` of structs | `value struct V { x: f64, y: f64 }`: copied where stored; change items in place, `ps[0].x += 1.0` (spec/values.md) |
| protocol (experimental, `fledge spec interfaces`) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |
| `static func +` (experimental) | `fn +(a: Point, b: Point) -> Point { return Point { x: a.x + b.x, y: a.y + b.y } }` |
| `enum`, `switch` | `enum E { A(int), B }`, `match` |
| `async`, actors | `let t = spawn work(5)`, `wait(t)`, `lock mu as v { }` |
| a class instance that several tasks change (`Sendable`) | a compile error (FDG0011, FDG0012): `let n = atomic(0)`, `lock mu as v { }`, a channel, or `parallel for q in ps { q.x += 1.0 }`, where each part changes its own `q` |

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
