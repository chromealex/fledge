# Generics

A function or struct can take types as parameters, written in `[ ]` after its name.

```
struct Pair[A, B] {
    a: A
    b: B
}

fn first[T](items: [T]) -> T? {
    if len(items) == 0 {
        return none
    }
    return items[0]
}

fn largest[T: ord](items: [T]) -> T {   // T must have `<`: numbers or str
    var m = items[0]
    for x in items {
        if x > m {
            m = x
        }
    }
    return m
}

fn swap[A, B](p: Pair[A, B]) -> Pair[B, A] {
    return Pair { a: p.b, b: p.a }
}

fn main() {
    print(first([3, 4]) ?? 0)            // T is int
    print(largest(["b", "c", "a"]))      // T is str
    let p = swap(Pair { a: 1, b: "x" })  // Pair[str, int]
    print(p.a)
    let e = first[float]([])             // nothing to infer from: write the type
    let q: Pair[int, [str]] = Pair { a: 1, b: [] }
}
```

- Type arguments come from the arguments of a call, then from the type the result should have. Inline
  functions are checked last, so `apply(items, x => x * 2)` knows x. Write them when nothing tells:
  `first[int]([])`, `Pair[int, str] { a: 1, b: "" }`, or `let p: Pair[int, str] = ...`.
- Type parameters work everywhere a type does: `[T]`, `{K: V}`, `T?`, `T!E`, `fn(T) -> U`, `Pair[T, int]`.
- An int argument beside a long makes T a long. An array of `u8` gives T = u8; a variable of type T is then an int.
- A generic function is no value by itself. Where a fn type is expected it becomes the instance for that type:
  `let f: fn(int) -> int = same`, `map(items, same)`. Otherwise wrap it: `x => same(x)`.
- `T` cannot be a `T?` if the function uses `T?`: a value is wrapped only once.

## Constraints

Without a constraint, a T can only be stored, passed, returned and put into arrays, maps and structs.
Operators and some built-ins need one of these; join several with `+`: `[K: key + ord]`.

| Constraint | Allows | Types |
|---|---|---|
| `eq` | `==`, `!=`, `contains`, `find`, `print`, `str`, `"{x}"` | numbers, bool, str, enums without values |
| `ord` | also `< <= > >=`, `min`, `max`, `sort` | numbers, str |
| `num` | also `+ - * /`, unary `-`, `abs`, `int(x)`, `float(x)` | int, long, u64, i128, u128, float |
| `key` | map key `{K: V}`, `unique`, `hash`, and `eq` | int, long, u64, str, enums without values |

A literal is not a T: `x + 1` needs x to be an int. Take start values as parameters: `total(items, 0)`.
`sum` of a `[T]` is not allowed, since ints add up to a long.

## How it works

Each set of type arguments makes an instance: a copy of the function or struct with real types, checked and
compiled like hand-written code, so generics cost nothing at run time. A generic function is also checked once
for itself, so a missing constraint is found even before any call. An error that only one instance has names
it: `(in largest[Point], where T is Point)`.

## Why `[T]` and not `<T>`

Fledge already uses `<` as an operator, and `first<int>(x)` reads as two comparisons. Brackets after a name are
free: a type that is an array starts with `[`, as in `[T]`; `a[i]` and `a[i..j]` are never followed by `(` or
`{`; and `fn(int) -> bool` has no name. Go and Python 3.12 write generics the same way. Code in the style of
Rust, TypeScript, Java or C# gets a fix (FDG0003): `fn f<T: Ord>`, `where T: Ord`, `<T extends Comparable<T>>`,
`Vec<T>` and `List<T>` (to `[T]`), `HashMap<K, V>` (to `{K: V}`), `Pair<int, str>`, `first<int>(x)`.
Python's `list[int]`, `dict[str, int]` and `Optional[int]` get one too.

## Errors

FDG0016: a type argument without a constraint it needs (`T of largest must be ord ...; Point is not`), an
operation on T that needs a constraint (with the fix that adds it), a type parameter that the arguments do not
tell, a wrong number of type arguments, or instances that never end (`f[T]` calling `f[[T]]`).

## Candidates in the standard library

`math.clamp` is generic: `clamp[T: ord](x: T, lo: T, hi: T) -> T`. Not changed yet: `random.shuffle` and
`random.pick` take any array through a special case in the checker, because the C side gets the array itself;
a generic needs a way to pass a `[T]` to C. The fixed-size vectors of `vector` (`add2`, `add3`, `add4`) differ
in their fields, not in a type, so generics do not merge them.
