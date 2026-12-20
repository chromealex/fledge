# From C and C++ to Fledge

No pointers, manual memory, headers, macros or classes; a bad index or int overflow stops the program, and an index that is always bad does not compile (FDG0030).

| C / C++ | Fledge |
|---|---|
| `int`, `long long`, `double` | `int` (32-bit), `long`, `f64` |
| `uint8_t`, `int16_t` in arrays | `[u8]`, `[i16]`; reading one gives an int |
| `char*`, `std::string` | `str`, immutable bytes: `s[0]` is an int, `s[0..2]` a str |
| unsigned arithmetic that wraps, `-fwrapv` | `unchecked(n*31+k)`, `unchecked { n += k }` (spec/numbers.md) |
| `int a[n]`, `std::vector<int>` | `var a = array(n, 0)`; `push(xs, 4)` |
| `std::vector<S> v(n)`, `int t[n][4]` | `map(range(0, n), i => Point { x: 0.0, y: 0.0 })`, `map(range(0, n), i => array(4, 0))`, not push in a loop: item j is there before it is set. `array(n, x)` is for numbers, texts and value structs: an array or plain struct would be one shared by all places |
| `std::map`, `unordered_map` | `{str: int}` (insertion order); sorted: `use collections` |
| classes | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `struct` by value, `std::vector<S>` of structs | `value struct V { x: f64, y: f64 }`: copied where stored; change items in place, `ps[0].x += 1.0` (spec/values.md) |
| virtual functions, abstract class (experimental, `fledge spec interfaces`) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |
| `operator+`, `operator[]` (experimental) | `fn +(a: Point, b: Point) -> Point { return Point { x: a.x + b.x, y: a.y + b.y } }` |
| `NULL`, error codes | `return none`; `fn f() -> int! { fail("bad") }` (a str or enum, not int) |
| `switch` | `match n { 1 => show(1), _ => show(2) }` |
| `int main(int argc, char** argv)` | `fn main() { }`, `args()`, `exit(1)` |
| templates | `fn top[T: ord](a: [T]) -> T { return a[0] }` |
| `#include` | `use util` |
| `malloc`, `free` | none: memory is freed by regions |
| threads, OpenMP | `let t = spawn work(5)`, `wait(t)`, `parallel for i in 0..n { show(i) }` |

C functions: `fledge spec c`.

## Moving a C++ program piece by piece

Mark the functions C++ calls `@export fn`, build `fledge build --release --lib static FILE`, and include the
header it writes (`fledge spec export`). `@c struct` keeps the field order of C, so existing structs pass as
they are. One rule: a str, array or function value a call gives is freed when the call after the next one
on that thread starts. Copy it, or call `X_keep()`:

```c
fl_str name = geo_name(id);   // kept in a member
geo_step(dt);
geo_step(dt);
use(name);                    // wrong: freed when the second step began
geo_keep();                   // right, after geo_name: stays until geo_thread_end()
```

Link tests with the debug library (`fledge build --lib`, no `--release`): it stops such a call with FDG1031.

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `for (int i = 0; i < n; i++) { }`, `for (auto& w : words) { }` | `for i in 0..n { }`, `for w in words { }` | yes |
| `int q = 5`, `auto q = 5` | `var q: int = 5`, `let q = 5` | yes |
| `printf("%d %s\n", n, s)` | `print($"{n} {s}")` | yes |
| `int f(int a) { return a }`, `struct S { int a; }` | `fn f(a: int) -> int { return a }`, `struct S { a: int }` | yes |
| `let q = n > 0 ? 1 : 2` | `let q = match n > 0 { true => 1, false => 2 }` | yes |
| `let q = (double)n` | `let q = f64(n)` | no |
