# From Rust to Fledge

Rust without lifetimes, borrows or methods (traits: `interface`, experimental); arrays, maps and structs are shared; a `value struct` is copied. An index that is always out of range does not compile (FDG0030), also behind a check of `len`. `T!E` fails with an enum: `fail(Frozen(id))`.

| Rust | Fledge |
|---|---|
| `i32`, `i64` | `int` (overflow stops), `long` |
| `a.wrapping_add(b)`, `x as u8` in a store; overflow checks of `i64` | `unchecked(n+k)`, `unchecked { n *= 31 }`; `checked(big*2)` |
| `String`, `Vec<i32>`, `HashMap<String, i32>` | `str`, `[int]`, `{str: int}` |
| `Option<i32>`, `Some(x)`, `None` | `int?`, the value, `return none`; `lookup(s) ?? 0` |
| `Result<i32, String>`, `Err(e)` | `int!`, `fail("bad")`; `parse(s)?` |
| methods | `fn norm(p: Point) -> f64 { return p.x }` |
| `#[derive(Copy, Clone)] struct`, `Vec<S>` of structs | `value struct V { x: f64, y: f64 }`: copied where stored; change items in place, `ps[0].x += 1.0` (spec/values.md) |
| `vec![0; n]`, `vec![vec![0; 4]; n]` | `array(n, 0)`, `map(range(0, n), i => array(4, 0))` |
| `&[i32]`, `&mut`, `mod` | `fn f(xs: [int]) { }`, `use util` |
| traits | `fn top[T: ord](a: [T]) -> T { return a[0] }` |
| `trait`, `impl Trait for T`, `dyn Trait` (experimental, `fledge spec interfaces`) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |
| `impl Add for P`, `impl Index` (experimental) | `fn +(a: Point, b: Point) -> Point { return Point { x: a.x + b.x, y: a.y + b.y } }` |
| `impl Iterator for Q` | `use fs`, `let l = fs.lines(path)?`, `for line in l { show(len(line)) }`, `if fs.err(l)!="" { fail(fs.err(l)) }`; your own: fledge spec streams |
| iterators | `map(xs, v => v * 2)`, `filter(xs, v => v > 1)`, `sum(xs)` |
| `entry(k).or_insert(0)` | `get(m, "a", 0)` |
| `thread::spawn`, rayon | `let t = spawn work(5)`, `wait(t)`, `parallel for i in 0..n { show(i) }` |
| `Send`, `Sync`, `iter_mut().par_bridge()` | a compile error (FDG0011, FDG0012): `let n = atomic(0)`, `lock mu as v { }`, a channel, or `parallel for q in ps { q.x += 1.0 }`, where each part changes its own `q` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `let mut q = 1`, `let q: Option<i32> = Some(3)`, `let q = parse(s).unwrap()` | `var q = 1`, `let q: int? = 3`, `let q = parse(s)?` | yes |
| `fn f(a: &str) -> String { a.to_string() }` | `fn f(a: str) -> str { return a }` | yes |
| `for (i, w) in words.iter().enumerate() { }` | `for i in 0..len(words) { let w = words[i] }` | yes |
| `let q = n as f64`, `let q = if ok { 1 } else { 2 }` | `f64(n)`, `match ok { true => 1, false => 2 }` | yes |
| `let q = Point::new(1.0, 2.0)` | `Point { x: 1.0, y: 2.0 }` | yes |
| `let q = vec![1, 2]`, `let q: Vec<int> = xs.iter().map(\|v\| v * 2).collect()` | `[1, 2]`, `map(xs, v => v * 2)` | no |
| `impl P { fn len(&self) -> f64 { self.x } }` | `fn len2(p: Point) -> f64 { return p.x }` | no |
