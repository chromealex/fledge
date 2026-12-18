# From PHP to Fledge

Compiled and statically typed; names have no `$`. An array is a list `[int]` or a map `{str: int}`.

| PHP | Fledge |
|---|---|
| `$x = 1` | `let x = 1` (fixed) or `var x = 1` |
| `int`, `float` | `int` (32-bit; overflow stops), `long`, `f64` |
| `["a" => 1]`, `[]` | `{"a": 1}`; empty: `let m: {str: int} = {}` |
| `null`, `?int` | `int?` and `return none`; `lookup(s) ?? 0` |
| `throw`, `try`/`catch` | `fn f() -> int! { fail("bad") }`; `parse(s)?` or `if let v = parse(s) { } else e { }` |
| `"n = $n"`, `"{$p->x}"`, `.` | `$"n = {n}"`, `$"{p.x}"`, `+` |
| `function f(int $a): int` | `fn f(a: int) -> int { return a }` |
| `foreach ($xs as $x)` | `for v in xs { show(v) }` |
| `foreach ($m as $k => $v)` | `for k in keys(m) { show(m[k]) }` |
| `isset($m[$k])`, `$m[$k] ?? 0` | `has(m, "a")`, `get(m, "a", 0)` |
| `usort`, `array_map` | `sort_by(ps, q => q.x)`, `map(xs, v => v * 2)` |
| class, `$this->x` | `struct P { x: f64, y: f64 }`, `fn norm(p: P) -> f64 { return p.x }` |
| `echo` | `print(s)` |

## Habits that are wrong in Fledge

| Habit | Fledge | fix |
|---|---|---|
| `let q = explode(",", s)`, `implode(",", words)` | `split(s, ",")`, `join(words, ",")` | yes |
| `let q = count(xs)`, `strlen(s)`, `strtoupper(s)`, `intval(s)` | `len(xs)`, `len(s)`, `upper(s)`, `int(s)` | yes |
| `let q = in_array(3, xs)`, `str_replace("a", "b", s)` | `contains(xs, 3)`, `replace(s, "a", "b")` | yes |
| `let q = ok ? 1 : 2` | `let q = match ok { true => 1, false => 2 }` | yes |
| `foreach (words as w) { }` | `for w in words { }` | no |
| `let q = "a" . s` | `let q = "a" + s` | no |
| `n++` | `n += 1` | no |
