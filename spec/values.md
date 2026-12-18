# Value structs

EXPERIMENTAL: `value struct` waits for the owner's decision; it may change in a 1.x release.

## `value struct`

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
- `value` is no keyword: only right before `struct`.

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
