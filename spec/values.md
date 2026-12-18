# Value structs

Programs never see this: a struct keeps the meaning of SPEC.md (shared) and its results do not change. It is how
the compiled backends (`fledge build`, `--release`, `fledge run`) keep small structs out of the heap.

## Which structs

A struct is a value struct when its data can never be changed after it is made, so a copy and a second name for the
same data cannot be told apart:

- vectors and matrices (`vec2`..`vec4`, `ivec*`, `uvec*`, `bvec*`, `mat2`..`mat4`, quat): already values
  (spec/shaders.md); assignments to their lanes change the place that holds them;
- a user struct (also each use of a generic one, like `Pair[int, float]`) that
  - no statement in the program changes a field of (`p.x = 1.0`, `p.x += 1.0`, `p.v.x = 1.0`),
  - has only numbers, `bool`, plain enums and value structs in its fields, at least one field,
  - takes at most 64 bytes with its fields inline,
  - is not a parameter or result of an `extern fn`, inside or through its fields.

A struct that holds itself, through its fields, is never one. `fledge check` does not report which structs are values.

## How they are kept

- A local, parameter or result is its numbers: in registers, or a C struct passed by value. A function returns a
  value struct as several values (Cranelift) or a C struct.
- An array of them holds the structs inline: `[Point]` is a block of `{x, y, z, mass}`; a field of another struct
  and a payload of an enum variant are inline too. Fields have fixed offsets; numbers are sorted by size.
- A map value, a capture of a closure and code that knows only pointers (built-ins of the runtime) get a copy in the
  arena (a box), freed with the arena as any other value.
- The interpreter and the VM keep every struct on the heap; that gives the same results.
