# Values: what is shared, what is copied, in which order

Stable: shared or copied, order, loops. EXPERIMENTAL: `value struct` (below).

Tests: sharing.fdg, aliasing.fdg, copies.fdg, order.fdg and value_shared.fdg in tests/semantics, with the same output in every mode
(tests/semantics.sh).

## Shared or copied

| Type | `let b = a`, an argument, a `return`, a store, a capture |
|---|---|
| numbers, `bool`, enums without values, vectors, `value struct` | a copy |
| `str` | nobody can change one, so it makes no difference |
| array, map, `struct`, enum with values | a second name for the same data: a change through one is seen through all |
| function value | the same function with what it captured |
| channel, task, mutex, atomic, ring, graph | the same object |
| `ptr` | the same address |

- A store into a variable (`xs = ys`, `s += "c"`) changes this name only, never the data that it named before.
- `copy(x)`, a slice `a[i..j]`, `map`, `filter` and `keys` give a new array or map with the same items: the outer one
  is new, items that are arrays, maps or structs are still shared.
- `array(n, x)` makes every array, map and struct that is written in `x` anew for each place: `array(2, array(3, 0))` has
  two rows. A name inside is shared: `array(10, Unit { hp: 100, team: red })` has ten units and one `red`. A call runs
  once, even at length zero. The size comes first, then reads and calls from left to right. A call may give
  a number, a str or a value struct there. A user function returning an array, map or shared struct, or a
  reference alone as in `array(2, row)`, gives FDG0032. Use `array(2, copy(row))` for a shallow copy in each
  place or `map(range(0, 2), i => row)` to share one row. The same rules apply to concrete generic types.
  The input of a shallow operation such as `copy`, `filter` or `map` is evaluated once. With
  `array(2, copy([[1]]))`, each slot has its own outer array and both contain the same inner `[1]`.
  The same holds for `filter([[1]], x => true)` and `map([[1]], x => x)`. A new array in the result of
  the callback, as in `array(2, map([1], x => [x]))`, is fresh in each slot.
  Channels, locks and functions are shared.
- `sort`, `sort_by` and `reverse` change the array itself. `sort_by` keeps the order of items with equal keys.
- An inline function captures the value that a variable has when the function is made: `var k = 10`, `let f = t => t+k`,
  `k = 20`, then `f(1)` is 11. Captured arrays, maps and structs are shared, as with any other name.
- Two parameters may name the same data; the function then sees each change through both.
- Values for other threads are copied in full, not only their outer part (spec/concurrency.md).

## Aliasing

Two names for the same data see each other's changes; nothing else is promised. This is what every mode does in 1.0
(tests/semantics/aliasing.fdg); the compiler does not look for aliases and does not warn about them.

- An item or field can be a second name: after `ps[1] = ps[0]`, `push(qs, qs[0])` or `p.child = q`, a change
  through either name is seen through the other. `for p in ps` gives each item itself, so `p.a += 1` changes it,
  twice when two slots hold the same struct.
- A function gets the caller's data, not a copy. It may change it, also through two parameters that name the same
  thing. A parameter cannot be given new data (FDG0007); a `var` copy of it can, and that changes only the `var`.
- An inline function shares the arrays, maps and structs that it captured with the code around it, both ways.
- A map value, an optional and a field are names too: `m[k] = s` then `s.xs = [..]` changes `m[k].xs`.
- A `value struct` is never shared: in an array, a map, a field of a plain struct or a variable it is a copy of its own
  (`let t0 = ts[0]` keeps its values when `ts[0]` changes). The plain struct that holds one is still shared, so
  `h2 = h` then a change to `h2.t.id` is seen as `h.t.id`.
- Storing data into the place that already holds it (`xs = xs`, `a[0] = a[0]`) changes nothing.
- A struct may hold itself through an optional or an array field (`child: P?`, `push(n.kids, n)`); the cycle is
  shared like any other struct.

## Order

- Everything runs left to right, one step at a time: arguments, operands, items of `[...]`, fields of `P { ... }` in the
  order written, keys and values of `{...}` pair by pair. Only `&&`, `||` and `??` may skip their right side.
- An operand is read when its turn comes: with `a[0]` 1 and `bump(a)` adding 1 to it, `a[0]+bump(a)` is 1+2 and
  `bump(a)+a[0]` is 2+2.
- `a[i] = e`: first `a`, then `i`, then `e`, then the store. The place is fixed before `e` runs, so when `e` gives the
  field `s.xs` a new array, `s.xs[0] = e` still writes into the old one. An array that `e` grows stays the same array.
- `a[i] += e` reads `a[i]` before `e` runs: what `e` writes there is lost.
- `m[k] = e` looks for the key after `e` ran.

## Loops over data that changes

- `for x in xs` looks at the length before each round: items that the body pushes are visited too, items it pops are not.
  `remove` of an item before the current one moves the rest down, so the next item is skipped.
- `range(5, 1)` is an empty array. Of an empty array `any` is false, `all` is true, `sum` and `count` are 0.
- `unique` keeps the first of equal items, in their order.
  A new array for the variable (`xs = [...]`) changes nothing for the loop that runs.
- `for i in a..b` computes `a` and `b` once. It does nothing when `b` is not greater than `a`.
- `keys(m)` is an array of its own: the body may add and remove keys.
- A map keeps its keys in the order they were added. A new value for a key keeps its place; a key that was removed and
  added again goes to the end. `keys` and JSON use this order in every mode.

## `value struct`

Experimental in 1.0, unlike the rest of this page (`fledge spec stability`).

It may change in a 1.x release.

```
value struct Transform {
	pos: vec3
	vel: vec3
	id: int
}

fn step(ts: [Transform], dt: f32) {
	for i in 0..len(ts) {
		ts[i].pos += ts[i].vel * dt      // changes the item in place
	}
}
```

A `value struct` is a value, like a number or a vector: every variable, item and field holds one of its own.

- Storing makes a copy: `let b = a`, `var b = xs[i]`, `xs[i] = a`, `push(xs, a)`, `T { f: a }`, `m[k] = a`, an
  argument, a `return`, a variant, a capture of an inline function. Changing one never changes another.
- A change goes to the place written: `xs[i].pos.x += 1.0`, `t.vel = v`, `m[k].hp -= 1`, `h.t.id = 2` for a
  plain struct `h`. The variable must be a `var`. A `let`, a parameter, a `for x in` variable and a `match` name
  cannot be changed (FDG0007): they are copies, and the change would reach nothing.
- Fields: numbers, `bool`, enums without values, vectors and other value structs, any number of them (FDG0022).
  Data with a str, array, map or enum with values is shared: write a plain `struct`.
- `[Transform]` holds the structs one after the other, with no memory per item; changes and copies allocate
  nothing. `==` does not compare structs, as for plain ones. `value struct Pair[A, B]` is generic; each use
  must give field types a value struct may hold.
- `value` is no keyword: only right before `struct`. `@c value struct` keeps the fields as C does (`fledge spec export`).

## How to think about it

- `struct` is a reference (a class in Python, Java, C#, JS): `let b = a` is a second name for the same data.
  `value struct` is a value (a struct in C, Go, Rust, C# or Swift): `let b = a` is a second struct.
- Change data where it lives: loop over indexes, `ts[i].x += 1`. `for t in ts { t.x += 1 }` is an error.
- A function changes value structs through an array and an index, or returns the new one: `t = moved(t, dt)`.
- `parallel for i in a..b` may change item i of an array of value structs in place, `ts[i].pos += v`: each part
  owns its own items. The body then uses that array, and any other of its type, only as `ts[i]` and `len(ts)`
  (FDG0011).
- FDG2004 warns when a `var` copy is changed and nothing reads it afterwards: `var e = es[i]` then
  `e.hp -= 1` leaves `es[i]` as it was. Write `es[i].hp -= 1`, or store it back with `es[i] = e`.

## From `struct` to `value struct`

A plain `struct` keeps its meaning; `fledge fix` never adds or removes `value`, so existing programs do not
change. After you add `value` to a struct, `fledge check` shows where code relied on sharing:

- FDG0007: a change through a `let` (the fix makes it a `var`), a parameter, a loop or a pattern variable;
- FDG0022: a field that a value struct cannot hold;
- FDG2004: a change to a copy that is lost.

It cannot see a `var` copy that is changed and then read, by code that expected the original to change too:
look for `var x = items[i]` and stores of the same struct into two places.

## Plain structs kept as values

Programs never see this. A plain struct is kept as a value by the compiled backends (`fledge build`,
`--release`, `fledge run`), with no change in results, when
- no statement in the program changes a field of it (`p.x = 1.0`, `p.x += 1.0`, `p.v.x = 1.0`),
- it has only numbers, `bool`, plain enums and value structs in its fields, at least one field,
- it takes at most 64 bytes with its fields inline,
- it is not a parameter or result of an `extern fn`, inside or through its fields.

A struct that holds itself, through its fields, is never one. `fledge check` does not report which structs are values.

## How they are kept

- A local, parameter or result is its numbers: in registers, or a C struct passed by value. A function returns a
  value struct as several values (Cranelift) or a C struct.
- An array of them holds the structs inline: `[Point]` is a block of `{x, y, z, mass}`; a field of another struct
  and a payload of an enum variant are inline too. Fields have fixed offsets; numbers are sorted by size.
- A map value, a capture of a closure and code that knows only pointers (built-ins of the runtime) get a copy in the
  arena (a box), freed with the arena as any other value.
- The interpreter and the VM keep every struct on the heap and copy a `value struct` where it is stored (src/values.rs,
  `copies`); that gives the same results.
