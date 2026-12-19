# Numbers

Every rule here holds in every mode (`run`, `build`, `build --release`, `run --interpret`) and with any number of
threads; tests/semantics.sh compares them byte for byte, on macOS arm64 so far. The same is meant to hold on every
system; CI still has to show it for Linux, Windows and x86-64. The exceptions are listed under
"What may differ".

## Integers

- `int`: `+`, `-`, `*`, unary `-`, `abs`, `x++` and `x -= y` stop the program with FDG1017 when the result does not
  fit in 32 bits. `long`, `u64`, `i128` and `u128` wrap (two's complement): `abs` and `-` of the smallest long give it
  back. `sum` of ints is a long and wraps as one.
- `/` rounds towards zero and `%` has the sign of the left side: `-7/2` is -3, `-7%2` is -1, `7%-2` is 1.
  A zero on the right is FDG1002. The smallest `int`, `long` or `i128` with -1 on the right is FDG1003, for `%` too.
- Shifts use the low 5 bits of the right side for int, 6 for long and u64, 7 for i128 and u128: `1<<33` is 2 and
  `1<<-1` is `1<<31`. `<<` drops the bits that leave and is never an error, also for int. `>>` copies the sign of a
  signed number and puts zeros into an unsigned one.
- Items and fields of type `i8 i16 u8 u16 u32` check the range when a value is stored, also by `+=` (FDG1017).
- `int(x)` of a long, u64 that does not fit is FDG1017. `long(x)` of a u64 and `u64(x)` of a long keep the bits.
- `int`, `long`, `u64`, `f64` and `f32` of a bool are 1 or 0. Nothing turns a number into a bool: write `x!=0`.
- A `const` has the value that its expression has at run time. Where that would stop the program, it is a compile
  error.

## Floating point: f64 and f32

`f64` is the IEEE 754 binary64 type (C's `double`), `f32` binary32 (C's `float`). Both are full types:
variables, parameters, results, fields, array items (an `[f32]` takes 4 bytes an item), map values,
`T?` and `T!`. `double` is another name for f64 and `float` for f32 (see the synonyms line of SPEC.md).

- `f32 op f32` gives an f32, `f64 op f64` an f64. An f32 and an f64 together are an error (FDG0006) with a
  fix that converts the f32 side: `f64(x) + y`. There is no implicit conversion between them.
- Float literals take the expected type: `let x: f32 = 0.1`, `x * 2.0`, `[f32]` items, `f32?`, arguments,
  return values, and the functions of `map` and `sum` where an f32 is wanted (`let s: f32 = sum(a, x => 0.5)`).
  Without one, a literal is an f64: in `sum(a, x => 0.5) < y` write `f32(0.5)`. In an f32
  expression each literal and each operation is rounded to f32, in a `const` too: `16777216.0+1.0+1.0` is
  `16777216.0`.
- `1.5f` (C, C#, Java) is a habit: FDG0003 with the fix `f32(1.5)`.
- A literal with more digits than an f32 keeps (`let x: f32 = 0.123456789`) gives the warning FDG2003, with a
  fix that makes the variable an f64. A literal too large for f32 (`1e39`) is an error.
- A literal too large for f64 (`1e400`) is an error, FDG0006; infinity is `1.0 / 0.0` or `math.INF`. One too
  close to zero (`1e-400`) is 0.0, as `f64("1e-400")` is.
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
  NaN are false. `x != x` finds a NaN (`math.is_nan(x)` for f64). `-0.0 == 0.0`. `contains` and `find` compare with
  `==`, so they never find a NaN.
- `min(a, b)` is b when `b < a`, else a; `max(a, b)` is b when `b > a`, else a. So a NaN on the left stays, one on the
  right is passed over, and of `0.0` and `-0.0` the left one is taken. `min(xs)` and `max(xs)` do this from the first
  item on: `min([1.0, nan])` is 1.0, `min([nan, 1.0])` is NaN. The lanes of vectors follow the same rule.
- `sum` starts at `0.0` and adds from the first item to the last, however many threads help: `sum([-0.0])` is `0.0`.
  Sums are never regrouped.
- `-x` changes the sign also of a zero; `0.0 - x` gives `0.0` for `0.0`. `abs(-0.0)` is `0.0`; `sqrt` and `floor` of
  `-0.0` are `-0.0`.
- `sort` puts NaN last; `sort` and `sort_by` see `-0.0` and `0.0` as equal and keep their order.
- `int(x)`, `long(x)` and `u64(x)` of NaN are 0; of a value outside the range they are the nearest end of the range.
- `f32(x)` rounds to the nearest, a tie to even; too large gives an infinity, too small a zero of the same sign.
  Numbers below the normal range (subnormal) are kept, never turned into 0.
- Text: `inf`, `-inf` and `nan` are printed so; `f64(s)` and `f32(s)` accept decimal text with an optional
  exponent, and stop with FDG1015 on other text or a value out of range ("is not a valid f32",
  "is out of range for f32").

## Vectors and matrices on the CPU

Each lane follows the rules above, so these give the same bits in every mode (tests/semantics/vectors.fdg):

- `+ - * /` of vectors with vectors and with numbers, unary `-`; `%` of integer vectors; matrix times vector and times
  matrix (each lane is `a*x + b*y + c*z`, added from the left, never fused);
- `abs sign min max clamp saturate sqrt inversesqrt floor ceil fract round trunc radians degrees step mix smoothstep`,
  `select`, `dot length distance normalize cross reflect refract faceforward`, `transpose`, `determinant`, swizzles.
- `round` goes away from zero at a half: `round(-2.5)` is `-3.0`. `fma(a, b, c)` is one rounding when it is written so.
- `ivec` lanes stop with FDG1017 like an `int`, `uvec` lanes wrap at 32 bits. The error gives line 1 and not the line of
  the operation.
- `sin cos tan pow exp log` and their relatives come from the C library, see the next section.

## What may differ

- Functions of `math` other than `sqrt`, `floor`, `ceil`, `trunc` and `round` come from the C library of the system:
  the last bit may differ between systems (spec/modules/math.md). tests/ok/std_rounding.fdg checks how the standard
  modules round.
- The sign and the payload of a NaN: which one an operation gives is not promised. A program does not see them:
  comparisons, text (`nan`), JSON (`null`), sorting, `min`, `max` and conversions are the same for every NaN, and
  `encoding` (`f64_bits`, `f64_le`, ...) and the binary form of `reflect` write every NaN as 7ff8000000000000 (f32:
  7fc00000), also one that was read with another sign or payload. Only C code and shaders that get the memory of
  floats can see the difference.
- C files of a program (`link`) and C libraries: their C compiler decides. It may fuse `a * b + c` into one rounding;
  `#pragma STDC FP_CONTRACT OFF` in the file turns that off where exact bits matter.
- Shaders on a GPU: the rules of its driver (spec/shaders.md). The same function on the CPU follows this page.

## In memory and in C

An f32 is a C `float` in arrays, fields, extern calls and the release build. The tree interpreter and the
bytecode VM hold an f32 as the f64 of the same value and round it to f32 after each operation; since an f64
has more than twice the digits of an f32, this gives exactly the f32 result.

## Migration from `float` = f64 (before 1.0)

Before this version `float` was the 64-bit type. `fledge fix --migrate-float FILE...` rewrites the word
`float` as a type or conversion to `f64` and `is_float` to `is_f64`; it reads tokens, so strings and comments
stay as they are. Run it once on old code before using a compiler where `float` is f32. Shader code
(`vec2`, `vec4` and the GPU functions) means f32 and keeps `float`.
