# Rust 1.99 reference for small programs

Built with `rustc --edition 2024 -O main.rs`. Only the standard library: no crates, no Cargo.toml.
In release builds integer overflow wraps silently; in debug builds it panics. Indexing out of range always panics.

## A program

```rust
use std::io::{self, BufWriter, Read, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); // without the program name
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();               // all of standard input; fails on invalid UTF-8
    let mut out = BufWriter::new(io::stdout().lock());
    for line in text.lines() {                                    // also drops "\r" of "\r\n"
        if line.trim().is_empty() {
            continue;
        }
        writeln!(out, "{}", line.to_uppercase()).unwrap();
    }
}
```

- `println!` locks stdout every call; for many lines use a `BufWriter` (it flushes when dropped at the end of main).
- Bytes instead of text: `let mut buf = Vec::new(); io::stdin().read_to_end(&mut buf)`; then work on `&[u8]`.
- Line by line: `for line in io::stdin().lock().lines() { let line = line.unwrap(); ... }` (needs `use std::io::BufRead`).
- Exit code: `std::process::exit(1)`; it does not run destructors, so flush a BufWriter first.
- Errors to stderr: `eprintln!("bad input")`.

## Numbers

| Type | Notes |
|---|---|
| `i32`, `i64`, `i128`, `u8`, `u32`, `u64`, `usize` | `usize` for lengths and indices; convert with `as` (truncates) or `try_from` |
| `f64` | `x as i64` saturates and rounds towards zero; NaN becomes 0 |

| Expression | Meaning |
|---|---|
| `"42".parse::<i64>()` | `Result`; `" 42"` and `"+42"`: spaces fail, `+` is accepted |
| `s.trim().parse::<usize>().unwrap()` | the usual way |
| `a / b`, `a % b` | integer division rounds towards zero; `%` has the sign of the left side; `b == 0` panics |
| `a.div_euclid(b)`, `a.rem_euclid(b)` | rounding down and a non-negative remainder |
| `a.checked_add(b)`, `checked_mul`, `checked_div` | `Option`, `None` on overflow or division by zero |
| `a.wrapping_add(b)`, `saturating_sub`, `overflowing_mul` | explicit overflow behaviour |
| `a.abs()`, `a.pow(3)`, `a.min(b)`, `a.max(b)`, `a.signum()` | methods, not functions |
| `x.sqrt()`, `x.floor()`, `x.round()`, `x.abs()` | f64 methods; `round` rounds halves away from zero |
| `i64::MAX`, `u64::MIN`, `f64::INFINITY` | limits |
| `format!("{:.2}", x)`, `format!("{:05}", n)`, `format!("{:>8}", s)`, `format!("{:<8}", s)` | formatting |

Literals take their type from use: `let x: i64 = 5;`, or a suffix `5i64`, `5usize`. Mixed types need `as`.
`(a as i128) * (b as i128)` for products that may pass 64 bits.

## Strings

`String` is owned, `&str` borrowed; both are UTF-8. `s.len()` counts bytes. Indexing `s[i]` is not allowed;
slicing `&s[a..b]` works on byte positions and panics inside a multi-byte character.

| Call | Result |
|---|---|
| `s.split_whitespace()` | iterator over parts, no empty ones |
| `s.split(',')`, `s.split(", ")`, `s.splitn(2, '=')`, `s.split_once(':')` | split_once gives `Option<(&str, &str)>` |
| `s.lines()` | lines without line breaks |
| `parts.join(",")` | on `Vec<String>` or `Vec<&str>` |
| `s.trim()`, `s.trim_start()`, `s.trim_end_matches('\n')` | |
| `s.to_lowercase()`, `s.to_ascii_lowercase()`, `c.to_ascii_uppercase()` | |
| `s.starts_with("ab")`, `s.ends_with('x')`, `s.contains("ab")` | |
| `s.find("ab")`, `s.rfind('x')` | `Option<usize>` byte position |
| `s.replace("a", "b")` | new String |
| `s.chars()`, `s.bytes()`, `s.char_indices()` | iterate characters, bytes, or (position, char) |
| `s.as_bytes()[i]` | the byte at i, a `u8`; `b'a'` is a byte literal |
| `c.is_ascii_digit()`, `c.is_ascii_alphabetic()`, `c.is_whitespace()`, `c.to_digit(10)` | on `char` and `u8` |
| `String::from_utf8(bytes).unwrap()`, `std::str::from_utf8(&bytes)` | bytes to text |
| `s.chars().rev().collect::<String>()` | reversed |
| `let mut s = String::new(); s.push('a'); s.push_str("bc");` | building |
| `format!("{}-{}", a, b)`, `write!(s, "{}", x)` | `write!` into a String needs `use std::fmt::Write` |
| `s.repeat(3)`, `" ".repeat(n)` | |

Comparing `&str` with `<` compares bytes. `String` derefs to `&str`: `&s` where a `&str` is wanted.

## Collections

| Type | Use |
|---|---|
| `Vec<T>` | `v.push(x)`, `v.pop()` (Option), `v.len()`, `v.insert(i, x)`, `v.remove(i)`, `v.extend(it)`, `v.truncate(n)` |
| `VecDeque<T>` | `push_back`, `push_front`, `pop_front`: queues |
| `HashMap<K, V>` | `m.insert(k, v)`, `m.get(&k)` (Option<&V>), `m.contains_key(&k)`, `m.remove(&k)` |
| `BTreeMap<K, V>` | sorted by key: iteration is in key order; `range(a..b)`, `first_key_value()` |
| `HashSet<T>`, `BTreeSet<T>` | `insert` returns false if present; `contains` |
| `BinaryHeap<T>` | max-heap; for a min-heap push `Reverse(x)` (`use std::cmp::Reverse`) |

All from `std::collections`.

- Counting: `*m.entry(k).or_insert(0) += 1;`
- Lists per key: `m.entry(k).or_insert_with(Vec::new).push(v);` or `.or_default()`.
- `m.get(&k).copied().unwrap_or(0)` for numbers.
- Iteration order of HashMap is random: sort before printing.
- `let mut keys: Vec<_> = m.keys().cloned().collect(); keys.sort();`
- `v.iter()`, `v.iter_mut()`, `v.into_iter()`: borrow, borrow mutably, take ownership.
- `v.contains(&x)`, `v.iter().position(|y| *y == x)`, `v.binary_search(&x)`.
- `v.windows(2)`, `v.chunks(3)`, `v.split_at(i)`, `v.swap(i, j)`, `v.reverse()`, `v.dedup()` (adjacent only).
- `vec![0; n]`, `vec![vec![0; w]; h]` (each row its own Vec).

## Sorting

- `v.sort()` (stable), `v.sort_unstable()`; f64 does not implement `Ord`: `v.sort_by(|a, b| a.total_cmp(b))`.
- `v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)))`: second field descending, then first ascending.
- `v.sort_by_key(|p| (std::cmp::Reverse(p.count), p.name.clone()))`.
- `v.iter().max()`, `min_by_key(|x| ...)`, `max_by(|a, b| a.total_cmp(b))`.

## Iterators

```rust
let nums: Vec<i64> = text.split_whitespace().map(|x| x.parse().unwrap()).collect();
let total: i64 = nums.iter().sum();
let evens: Vec<i64> = nums.iter().copied().filter(|x| x % 2 == 0).collect();
let longest = words.iter().max_by_key(|w| w.len());
for (i, x) in nums.iter().enumerate() { /* i: usize */ }
let pairs: Vec<(i64, i64)> = a.iter().copied().zip(b.iter().copied()).collect();
```

- `map`, `filter`, `filter_map`, `flat_map`, `take`, `skip`, `take_while`, `step_by`, `rev`, `chain`, `peekable`.
- `any`, `all`, `count`, `fold(0, |acc, x| acc + x)`, `position`, `find`, `last`, `nth`.
- `sum` and `product` need the type: `let s: i64 = it.sum();` or `.sum::<i64>()`.
- `collect` builds a `Vec`, `String`, `HashMap` (from pairs), or `Result<Vec<_>, _>` from Results.

## Ownership in short

- A value has one owner; `let b = a;` moves a `String` or `Vec` (a is no longer usable); `a.clone()` copies.
- `&x` borrows to read, `&mut x` to change; one `&mut` or many `&` at a time.
- Numbers, bool, char and tuples of them are `Copy`.
- A struct that is changed inside a loop while a reference into it is alive gives "cannot borrow as mutable":
  copy the needed value out first (`let v = m[&k];`) or use indices instead of references.
- Return owned values (`String`, `Vec`) from functions; take `&str` and `&[T]` as parameters.
- In closures that change captured variables use `let mut` and call them as `FnMut`.

## Structs, enums, errors

```rust
#[derive(Debug, Clone, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

enum Shape {
    Circle(Point, f64),
    Rect(Point, Point),
}

fn parse(line: &str) -> Result<Shape, String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("not a number: {s}"));
    match parts.as_slice() {
        ["circle", x, y, r] => Ok(Shape::Circle(Point { x: num(x)?, y: num(y)? }, num(r)?)),
        ["rect", a, b, c, d] => Ok(Shape::Rect(Point { x: num(a)?, y: num(b)? }, Point { x: num(c)?, y: num(d)? })),
        _ => Err(format!("unknown shape: {line}")),
    }
}

impl Shape {
    fn area(&self) -> f64 {
        match self {
            Shape::Circle(_, r) => std::f64::consts::PI * r * r,
            Shape::Rect(p, q) => ((q.x - p.x) * (q.y - p.y)).abs(),
        }
    }
}
```

- `?` returns the error early from a function returning `Result` or `Option`.
- `match` must cover every case; `_ =>` for the rest; `if let Some(x) = opt { }`; `let Some(x) = opt else { return };`.
- `unwrap()` panics on None/Err; `unwrap_or(d)`, `unwrap_or_default()`, `ok_or("msg")`.
- `impl std::fmt::Display for T` to print with `{}`; `#[derive(Debug)]` and `{:?}` for debugging.
- Recursive enums need `Box`: `enum Expr { Num(i64), Add(Box<Expr>, Box<Expr>) }`.
- Variables in `format!` strings: `format!("{name} has {n}")` uses names in scope (not expressions).

## Mistakes that cost time

- `s.split(' ')` keeps empty parts between double spaces; `split_whitespace` does not.
- The last line may lack `\n`; `lines()` handles that. A final empty line gives an empty item with `split('\n')`.
- `usize` subtraction below zero panics in debug and wraps in release: use `i64` for differences.
- `HashMap` order changes between runs: never print it unsorted.
- `x as usize` of a negative number gives a huge value.
- `char` is 4 bytes and not `u8`: compare bytes with `b'a'`, characters with `'a'`.
- `String + &str` works, `&str + &str` does not: `format!("{a}{b}")`.
- Closures borrowing a Vec while it is pushed to do not compile: collect first, then push.
- Recursion depth: the main thread has 8 MB of stack; deep recursion on big input can overflow it.
- Reading numbers with `parse()` fails on trailing `\r` or spaces: trim first.
- `{:.2}` rounds halves to even on the binary value: `format!("{:.2}", 2.675)` is `2.67`. Integers are exact.
- `i32` overflows at about 2.1 billion: use `i64` for sums.

## Standard library often used here

| Path | For |
|---|---|
| `std::io::{self, Read, BufRead, Write, BufWriter}` | input and output |
| `std::env::args` | arguments |
| `std::collections::{HashMap, HashSet, BTreeMap, BTreeSet, VecDeque, BinaryHeap}` | collections |
| `std::cmp::{Ordering, Reverse, min, max}` | comparisons |
| `std::fmt::{self, Display, Write as FmtWrite}` | formatting |
| `std::process::exit` | exit codes |
| `std::mem::{swap, take, replace}` | moving values out |
| `std::iter` | `iter::repeat(x).take(n)`, `iter::once`, `iter::from_fn` |
| `std::str::FromStr` | `impl FromStr for T` to use `parse::<T>()` |

There are no regular expressions, random numbers, dates or JSON in the standard library.

## Output

- `println!("{} {}", a, b)`, `println!("{a} {b}")`, `print!` without line break.
- `writeln!(out, ...)` returns a Result: `.unwrap()` it.
- `{:?}` prints Debug form with quotes and brackets: not for task output.
- `println!()` prints an empty line.
- f64 prints the shortest form that reads back: `0.1 + 0.2` prints `0.30000000000000004`, `1e16` prints `10000000000000000`.
- `bool` prints `true` / `false`.

## More about the language

- Statements end with `;`; the last expression of a block without `;` is its value: `let x = if a { 1 } else { 2 };`.
- `loop { ... break value; }` returns a value; labelled breaks: `'outer: for ... { break 'outer; }`.
- `for i in 0..n`, `for i in (0..n).rev()`, `for i in (0..n).step_by(2)`, `for i in 1..=n`.
- `while let Some(x) = stack.pop() { }`.
- Shadowing: `let x = x.trim();` makes a new variable with the same name.
- `const N: usize = 10;` at the top level; `static` for global data.
- Tuples: `let (a, b) = pair;`, `pair.0`; arrays `[i64; 4]` have a fixed length.
- Slices `&v[1..]`; `if let [first, rest @ ..] = v.as_slice()`.
- `impl` blocks hold methods: `fn area(&self) -> f64`, `fn grow(&mut self)`; `Self::new()`.
- Traits: `impl Ord for T` needs `PartialOrd`, `Eq`, `PartialEq`; deriving them compares fields in order.
- Generic functions: `fn largest<T: PartialOrd + Copy>(xs: &[T]) -> T`.
- Integer literals: `1_000_000`, `0xff`, `0b1010`.
- Characters: `'a' as u8`, `(b'a' + 1) as char`, `char::from_digit(d, 10)`.

## Checks before answering

- Does it compile in your head: every `Result` handled, every `match` complete, types of literals clear,
  no value used after it was moved, no `&mut` borrow alive while the same data is read?
- Do the examples come out exactly, including spaces, blank lines and the final line break?
- What happens with empty input, one item, and the largest input the task allows?
- Are ties sorted as the task says? Is HashMap output sorted?
- Can any `i64` operation overflow for the allowed input? Any `usize` go below zero?

## Compiler messages and what they mean

| Message | Fix |
|---|---|
| `E0382: borrow of moved value` / `use of moved value` | the value moved into a call or a `let`; `.clone()` it, borrow `&x`, or restructure |
| `E0502: cannot borrow as mutable because it is also borrowed as immutable` | a reference from the same data is still alive: copy the value out first or shorten its scope |
| `E0499: cannot borrow as mutable more than once at a time` | two `&mut` into one collection: use indices, `split_at_mut`, or two steps |
| `E0308: mismatched types` | conversions with `as`, `&` vs owned (`.to_string()`, `&s`), `Option` vs value (`Some`, `unwrap`) |
| `E0277: the trait bound ... is not satisfied` / `cannot be indexed by i32` | index with `usize`; derive `Ord`, `Hash`, `Clone`; `f64` has no `Ord` |
| `E0425: cannot find value` / `E0433: failed to resolve` | a typo or a missing `use std::collections::HashMap;` |
| `E0599: no method named 'x' found` | wrong type, or a trait not in scope (`use std::io::Write` for `writeln!`, `BufRead` for `lines`) |
| `E0106: missing lifetime specifier` | return an owned `String`/`Vec` instead of a reference |
| `E0384: cannot assign twice to immutable variable` | `let mut` |
| `E0596: cannot borrow as mutable, as it is not declared as mutable` | `let mut`, or `&mut self` in a method |
| `E0716: temporary value dropped while borrowed` | bind the temporary with `let` first |
| `E0004: non-exhaustive patterns` | add the missing arms or `_ =>` |
| `unused variable` (warning) | not an error; prefix with `_` |
| `thread 'main' panicked at ... index out of bounds` | at run time: check lengths |
| `attempt to subtract with overflow` | at run time in debug builds; here (`-O`) it wraps instead |
| `called Option::unwrap() on a None value` | at run time: handle the None |

## Generic code in short

```rust
fn largest<T: PartialOrd + Copy>(xs: &[T]) -> Option<T> {
    let mut it = xs.iter().copied();
    let first = it.next()?;
    Some(it.fold(first, |a, b| if b > a { b } else { a }))
}

struct Stack<T> {
    items: Vec<T>,
}

impl<T> Stack<T> {
    fn new() -> Self {
        Stack { items: Vec::new() }
    }
    fn push(&mut self, x: T) {
        self.items.push(x);
    }
    fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }
}
```

- `impl Trait` in argument position: `fn total(xs: impl Iterator<Item = i64>) -> i64`.
- `where` clauses for long bounds; `dyn Trait` with `Box<dyn Trait>` for mixed types.
- Closures as parameters: `fn apply<F: Fn(i64) -> i64>(f: F, x: i64) -> i64`.

## Bit operations and integers

- `&`, `|`, `^`, `!` (bitwise not on integers), `<<`, `>>`; shifting by the bit width or more panics in debug.
- `x.count_ones()`, `x.leading_zeros()`, `x.trailing_zeros()`, `x.rotate_left(n)`.
- `i64::from(x)` for lossless widening; `u32::try_from(x)` gives a Result.
- `x.abs_diff(y)` gives the unsigned difference without overflow.

## Recursion and memory

- The main thread's stack is 8 MB; for deep recursion run the work in a thread with a bigger stack:
  `std::thread::Builder::new().stack_size(1 << 28).spawn(work).unwrap().join().unwrap();`, or use a loop.
- Memory is freed when the owner goes out of scope; no garbage collector and no manual freeing.
- `Rc<RefCell<T>>` for shared mutable data (graphs with cycles); indices into a `Vec` are usually simpler.
