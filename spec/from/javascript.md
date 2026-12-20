# From JavaScript and TypeScript to Fledge

Static types; no classes, exceptions, `undefined` or globals.

| JavaScript | Fledge |
|---|---|
| `number` | `int` (32-bit; `7 / 2` is 3), `long`, `f64` |
| `const`, `let` | `let x = 1` (fixed), `var y = 2` |
| `null`, `undefined`, `??` | `int?`, `return none`, `lookup(s) ?? 0`, `if let v = lookup(s) { }` |
| `throw`, `try`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `map`, `filter`, `reduce` | `filter(map(xs, v => v * 2), v => v > 2)`, `sum(xs)` |
| `Array.from({ length: n }, () => Array(4).fill(0))` | `map(range(0, n), i => array(4, 0))` |
| `xs.sort((a, b) => a.x - b.x)` | `sort_by(ps, q => q.x)` (in place) |
| object, `Map` | a struct `Point { x: 1.0, y: 2.0 }`, or a map `m["b"] = 2` |
| class with methods | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `import` | `use util` loads util.fdg; all its items are public; files in a folder named internal are private to their module |
| `function*`, `[Symbol.iterator]` | `use fs`, `let l = fs.lines(path)?`, `for line in l { show(len(line)) }`, `if fs.err(l)!="" { fail(fs.err(l)) }`; your own: fledge spec streams |
| `async`, `await` | `let t = spawn work(5)`, `wait(t)`; `parallel for i in 0..n { show(i) }` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `let q = ok ? 1 : 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `console.log(n, s)`, `` `${n}` `` | `print($"{n} {s}")`, `$"{n}"` | yes |
| `for (let i = 0; i < n; i++) { }`, `for (const w of words) { }` | `for i in 0..n { }`, `for w in words { }` | yes |
| `function f(a: number): number { return a }` | `fn f(a: f64) -> f64 { return a }` | yes |
| `let q = parseInt(s)`, `s.toUpperCase()`, `Math.max(n, k)` | `int(s)`, `upper(s)`, `max(n, k)` | yes |
| `words.forEach(w => print(w))` | `for w in words { print(w) }` | no |
| `let f = v => v + 1` | `let f: fn(int) -> int = v => v + 1` | no |
| `let q = n === 3` | `let q = n == 3` | no |
