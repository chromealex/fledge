# Numbers

## Floating point: f64 and f32

`f64` is the IEEE 754 binary64 type (C's `double`), `f32` binary32 (C's `float`). Both are full types:
variables, parameters, results, fields, array items (an `[f32]` takes 4 bytes an item), map values,
`T?` and `T!`. `double` is another name for f64 and `float` for f32 (see the synonyms line of SPEC.md).

- `f32 op f32` gives an f32, `f64 op f64` an f64. An f32 and an f64 together are an error (FDG0006) with a
  fix that converts the f32 side: `f64(x) + y`. There is no implicit conversion between them.
- Float literals take the expected type: `let x: f32 = 0.1`, `x * 2.0`, `[f32]` items, `f32?`, arguments,
  return values, and the functions of `map` and `sum` where an f32 is wanted (`let s: f32 = sum(a, x => 0.5)`).
  Without one, a literal is an f64: in `sum(a, x => 0.5) < y` write `f32(0.5)`. A literal expression
  (`1.0 / 3.0`, `-0.5`, `sqrt(2.0)`) is rounded once to f32.
- `1.5f` (C, C#, Java) is a habit: FDG0003 with the fix `f32(1.5)`.
- A literal with more digits than an f32 keeps (`let x: f32 = 0.123456789`) gives the warning FDG2003, with a
  fix that makes the variable an f64. A literal too large for f32 (`1e39`) is an error.
- Conversions: `f32(x)` and `f64(x)` take any number or a decimal str; `int(x)`, `long(x)`, `u64(x)` of an
  f32 round towards zero as for f64; `str(x)` and `print(x)` write the shortest text that reads back as the
  same value of that type: `str(f32(0.1))` is `0.1`, `str(f64(f32(0.1)))` is `0.10000000149011612`.
  `float(x)` and `double(x)` are the same as `f32(x)` and `f64(x)`.
- An integer becomes an f32 in one rounding, also a long or i128: `f32(16777217)` is `16777216.0`.
- `abs`, `min`, `max`, `sqrt`, `floor`, `sum`, `sort`, `contains` and `find` work on f32 and give f32.
  `sum` of an `[f32]` adds in f32.
- `math.sin(x)` and the other functions of `math` call the C function for f32 (`sinf`) when the arguments
  are f32; `math.sinf(x)` is the same written out.

## Rules shared by f64 and f32

- Arithmetic is IEEE 754 with rounding to nearest even. Each `+ - * /` and `sqrt` is rounded to its type;
  `a * b + c` is never fused into one rounding (C builds use `-ffp-contract=off`). So all modes
  (`run`, `build`, `build --release`, `run --interpret`) give the same bits.
- Division by zero gives an infinity or NaN, never an error: `1.0 / 0.0` is inf, `0.0 / 0.0` is NaN.
- Comparisons follow IEEE: NaN is not equal to anything, also not to itself, and `<`, `<=`, `>`, `>=` with a
  NaN are false. `x != x` finds a NaN (`math.is_nan(x)` for f64). `-0.0 == 0.0`.
- `sort` puts NaN last.
- `int(x)` of NaN is 0; of a value outside the range it is the nearest end of the range.
- Text: `inf`, `-inf` and `nan` are printed so; `f64(s)` and `f32(s)` accept decimal text with an optional
  exponent, and stop with FDG1015 on other text or a value out of range ("is not a valid f32",
  "is out of range for f32").

## In memory and in C

An f32 is a C `float` in arrays, fields, extern calls and the release build. The tree interpreter and the
bytecode VM hold an f32 as the f64 of the same value and round it to f32 after each operation; since an f64
has more than twice the digits of an f32, this gives exactly the f32 result.

## Migration from `float` = f64 (version 0.5)

Before this version `float` was the 64-bit type. `fledge fix --migrate-float FILE...` rewrites the word
`float` as a type or conversion to `f64` and `is_float` to `is_f64`; it reads tokens, so strings and comments
stay as they are. Run it once on old code before using a compiler where `float` is f32. Shader code
(`vec2`, `vec4` and the GPU functions) means f32 and keeps `float`.
