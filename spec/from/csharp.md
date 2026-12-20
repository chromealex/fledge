# From C# to Fledge

Strings are as in C#. No classes, exceptions, properties, LINQ or `null` for every type.

| C# | Fledge |
|---|---|
| `int`, `long`, `double`, `float` | the same; `double` is `f64`, `float` is `f32` |
| `unchecked`, `checked` | the same words; without them int stops, long wraps: `unchecked(n*31)`, `checked { big += 1 }` |
| `string`, `List<int>`, `Dictionary<string, int>` | `str`, `[int]`, `{str: int}` |
| `int?`, `null` | `int?`, `return none`; other types are never none |
| `throw`, `try`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| class, record | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `struct` (by value), `S[]` of structs | `value struct V { x: f64, y: f64 }`: copied where stored; change items in place, `ps[0].x += 1.0` (spec/values.md) |
| interface (experimental, `fledge spec interfaces`) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |
| `operator +` (experimental) | `fn +(a: Point, b: Point) -> Point { return Point { x: a.x + b.x, y: a.y + b.y } }` |
| `new int[n]`, `new int[n, 4]` | `array(n, 0)`, `map(range(0, n), i => array(4, 0))` |
| LINQ `Where`, `Select`, `Sum`, `Any` | `map(filter(xs, v => v > 1), v => v * 2)`, `sum(xs)`, `any(xs, v => v > 2)` |
| `TryGetValue` | `get(m, "a", 0)` |
| `switch` expression | `let q = match n { 1 => "one", _ => "many" }` |
| generics | `fn top[T: ord](a: [T]) -> T { return a[0] }` |
| `IEnumerable<T>`, `yield return` | `use fs`, `let l = fs.lines(path)?`, `for line in l { show(len(line)) }`, `if fs.err(l)!="" { fail(fs.err(l)) }`; your own: fledge spec streams |
| `Task.Run`, `await`, `Parallel.For`, `lock` | `let t = spawn work(5)`, `wait(t)`, `parallel for i in 0..n { show(i) }`, `lock mu as v { }` |
| a variable or object that several tasks change | a compile error (FDG0011, FDG0012): `let n = atomic(0)`, `lock mu as v { }`, a channel, or `parallel for q in ps { q.x += 1.0 }`, where each part changes its own `q` |
| `using` | `use util` loads util.fdg |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `int q = 5`, `string t = "a"` | `var q: int = 5`, `var t: str = "a"` | yes |
| `foreach (var w in words) { }`, `for (int i = 0; i < n; i++) { }` | `for w in words { }`, `for i in 0..n { }` | yes |
| `static int F(int a) { return a }` | `fn F(a: int) -> int { return a }` | yes |
| `Console.WriteLine(n)`, `int.Parse(s)`, `s.ToUpper()`, `words.Add("c")`, `words.Count` | `print(n)`, `int(s)`, `upper(s)`, `push(words, "c")`, `len(words)` | yes |
| `let q = ok ? 1 : 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `let q = xs.Where(v => v > 1)` | `let q = filter(xs, v => v > 1)` | no |
