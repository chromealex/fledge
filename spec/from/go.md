# From Go to Fledge

Close to Go. Errors are a result type, not `(T, error)`; no methods or `defer`; interfaces are implemented explicitly.

| Go | Fledge |
|---|---|
| `int`, `int64`, `float64` | `int` (32-bit; overflow stops), `long`, `f64` |
| `int32` arithmetic that wraps | `unchecked(n*31+k)`, `unchecked { n += k }` |
| `nil` | `int?` and `return none` |
| `v, err := f(); if err != nil { return err }` | `let v = parse(s)?` |
| `fmt.Errorf("x %d", n)` | `fn f(k: int) -> int! { fail($"x {k}") }` |
| `for rows.Next()`, `iter.Seq` | `use fs`, `let l = fs.lines(path)?`, `for line in l { show(len(line)) }`, `if fs.err(l)!="" { fail(fs.err(l)) }`; your own: fledge spec streams |
| `for i, x := range xs` | `for i in 0..len(xs) { show(xs[i]) }`; `for v in xs { }` |
| `func (p P) Norm() float64` | `fn norm(p: Point) -> f64 { return p.x }` |
| a struct by value, `[]P` of structs | `value struct V { x: f64, y: f64 }`: copied where stored; change items in place, `ps[0].x += 1.0` (spec/values.md); a plain struct is shared, like a pointer |
| `make([]int, n)`, a table `[][]int` with its loop | `array(n, 0)`, `map(range(0, n), i => array(4, 0))` |
| `switch` | `match n { 1 => show(1), _ => show(2) }` |
| `go`, `chan`, `WaitGroup`, `Mutex` | `let t = spawn work(5)`, `wait(t)` is its result, `let c: chan[int] = channel(10)`, `let mu = mutex(0)`, `lock mu as v { v += 1 }` |
| a variable or struct that several goroutines change (`go test -race`) | a compile error (FDG0011, FDG0012): `let n = atomic(0)`, `lock mu as v { }`, a channel, or `parallel for q in ps { q.x += 1.0 }`, where each part changes its own `q` |
| `package`, `import` | `use util` loads util.fdg; files in a folder named internal are private as in Go, all else is public, `x` as well as `X` |
| interfaces (experimental, `fledge spec interfaces`; implemented explicitly) | `interface Sized { fn size(x: Self) -> int }`, `impl Sized for Point { fn size(p: Point) -> int { return 2 } }` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `q := 5`, `var q int = 5` | `let q = 5`, `var q: int = 5` | yes |
| `for i := 0; i < n; i++ { }`, `for _, w := range words { }` | `for i in 0..n { }`, `for w in words { }` | yes |
| `for n > 0 { }`, `for { }` | `while n > 0 { }`, `while true { }` | yes |
| `func f(a int) int { return a }` | `fn f(a: int) -> int { return a }` | yes |
| `let q: []int = []`, `let w: map[string]int = {}` | `let q: [int] = []`, `let w: {str: int} = {}` | yes |
| `fmt.Println(n, s)`, `fmt.Sprintf("%d", n)`, `strconv.Atoi(s)`, `strings.ToUpper(s)` | `print($"{n} {s}")`, `$"{n}"`, `int(s)`, `upper(s)` | yes |
| `type P struct { X int }` | `struct P { X: int }` | yes |
| `for i, w := range words { }` | `for i in 0..len(words) { let w = words[i] }` | no |
