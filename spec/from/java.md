# From Java and Kotlin to Fledge

No classes, boxing, exceptions, streams, or `null` for every type: structs, functions and result types.

| Java / Kotlin | Fledge |
|---|---|
| `int`, `long`, `double`, `Int`, `Double` | `int`, `long`, `f64` (`double` works too) |
| `int` arithmetic that wraps; `Math.addExact` of longs | `unchecked(n*31+k)`; `checked(big+1)`. Without a word int stops, long wraps |
| `String`, `List<Integer>`, `Map<String, Integer>` | `str`, `[int]`, `{str: int}` |
| `null`, `Optional`, `T?`, `?:` | `int?`, `return none`, `lookup(s) ?? 0` |
| `throw`, `try`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `new int[n]`, `new int[n][4]` | `array(n, 0)`, `map(range(0, n), i => array(4, 0))` |
| streams `map`, `filter`, `sum` | `map(filter(xs, v => v > 1), v => v * 2)`, `sum(xs)` |
| `list.size()`, `map.getOrDefault` | `len(xs)`, `get(m, "a", 0)` |
| class, record, data class | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| interface (experimental, `fledge spec interfaces`) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |
| generics | `fn top[T: ord](a: [T]) -> T { return a[0] }` |
| threads, `synchronized`, `AtomicLong` | `let t = spawn work(5)`, `wait(t)`, `lock mu as v { }`, `atomic(0)` |
| a field or object that several threads change | a compile error (FDG0011, FDG0012): `let n = atomic(0)`, `lock mu as v { }`, a channel, or `parallel for q in ps { q.x += 1.0 }`, where each part changes its own `q` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `int q = 5`, `val q = 5` | `var q: int = 5`, `let q = 5` | yes |
| `for (String w : words) { }`, `for ((i, w) in words.withIndex()) { }` | `for w in words { }`, `for i in 0..len(words) { let w = words[i] }` | yes |
| `public static int f(int a) { return a }`, `fun f(a: Int): Int { return a }` | `fn f(a: int) -> int { return a }` | yes |
| `System.out.println(n)`, `Integer.parseInt(s)`, `m.put("b", 2)`, `xs.add(4)` | `print(n)`, `int(s)`, `m["b"] = 2`, `push(xs, 4)` | yes |
| `let q = ok ? 1 : 2`, `let q = o ?: 0` | `match ok { true => 1, false => 2 }`, `o ?? 0` | yes |
| `let q = xs.stream().map(v -> v * 2).toList()` | `let q = map(xs, v => v * 2)` | no |
