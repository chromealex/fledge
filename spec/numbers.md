# Numbers

Every rule here holds in every mode (`run`, `build`, `build --release`, `run --interpret`) and with any number of
threads; tests/semantics.sh compares them byte for byte, and CI runs it on Linux, macOS and Windows, on x86-64 and arm64.
tests/semantics/simulation.fdg does it for the core of a whole game. The exceptions are listed under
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
- `int`, `long`, `u64`, `i128`, `u128`, `f64` and `f32` of a bool are 1 or 0, and of a str they read the number in it:
  `i128("5")`. Nothing turns a number into a bool: write `x!=0`.
- `unchecked` and `checked` change these rules for a piece of code, see below.
- A `const` has the value that its expression has at run time. Where that would stop the program, it is a compile
  error.

### checked and unchecked

Experimental in 1.0 (`fledge spec stability`).

```fledge
fn hash(s: str) -> int {
	var h = 17
	for c in s {
		unchecked { h = h*31+c }
	}
	return h
}
fn area(w: long, h: long) -> long {
	return checked(w*h)
}
fn main() {
	print($"{hash("fledge")} {area(3, 4)}")
}
```

`unchecked { ... }` and `checked { ... }` are statements, `unchecked(x)` and `checked(x)` are expressions with the value
and type of `x`. They say what happens when a result does not fit:

| | in `unchecked` | without either | in `checked` |
|---|---|---|---|
| int: `+ - *`, unary `-`, `abs`, `++`, `--`, `+=`, `-=`, `*=` | wraps | stops | stops |
| long, u64, i128, u128: the same | wraps | wraps | stops |
| `int(x)` of a larger type, `long(x)` of a 128-bit one | keeps the low bits | stops | stops |
| `u64(x)`, `long(x)` of a u64, `i128(x)` of a u128, `u128(x)` of an i128 | keeps the bits | keeps the bits | stops |
| a value stored as `i8 i16 u8 u16 u32` | keeps the low bits | stops | stops |

- To wrap is two's complement: the low 32 bits for an int. To stop is FDG1017.
- Only this changes. Division by zero, the smallest number divided by -1 (also `%`), array indexes, slices, sizes and the stack are
  checked in both; shifts, floats and `int(x)` of a float, which is limited to the range, stay as they are.
- What counts is the text: code of a called function has its own rules, and so have `sum` and other built-ins,
  and operators of vectors (`ivec2`) and of your own types. The lanes as such, `v.x+1`, follow the text.
  Function values and `{...}` of a text written inside are inside. With one in the other, the innermost wins.
  For a store, the statement or literal that stores has to be inside: `b[0] = unchecked(x)` still checks the u8.
- `requires`, `ensures` and `invariant` always follow the normal rules; `assert` follows the block it stands in.
- `unchecked(x)` and `checked(x)` give what x is on its own. Without a word, ints are computed as longs where a long is
  wanted, and everything as 128 bits where an i128 is, also in `<<` and inside `long(x)`, `u64(x)`, `i128(x)` and
  `u128(x)`: `let n: long = a*b` and `long(a*b)` cannot overflow. But `let n: long = unchecked(a*b)` and
  `long(unchecked(a*b))` wrap at 32 bits first, as in C#, and `checked(a*b)` stops there. A block has no such effect:
  in `unchecked { let n: long = a*b }` and for `long(a*b)` in a block, the product is computed as a long, as outside.
- A `const` that overflows in `checked` is a compile error; in `unchecked` it wraps.
- A `+=` sum of `parallel for` cannot stand in `checked` (FDG0011): whether one of its parts fits would depend on how the
  rounds are split. Add outside of `checked`, or use a plain `for`.
- In code for the GPU ints wrap in any case: `unchecked` changes nothing there, `checked` is an error (FDG0013).
- Where the compiler knows that nothing can overflow, they cost nothing and change nothing (`fledge lint`: FDG2111).
- The two words are no keywords: variables and fields may have these names, functions, types and modules not.

In other languages: C# has the same two words. `unchecked(a+b)` is Rust's `a.wrapping_add(b)`, Swift's `a &+ b`,
Zig's `a +% b`, and `a+b` of ints in Java, Go and C with `-fwrapv`.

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
- `abs` takes every number type; of a u64 or u128 it gives the number itself.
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
  The sign of zero in each of these: tests/semantics/zero_sign.fdg.
- `int(x)`, `long(x)`, `u64(x)`, `i128(x)` and `u128(x)` of NaN are 0; of a value outside the range they
  are the nearest end of the range.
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

Vectors of f64, f32, long and int lanes for vector instructions of the CPU (`f64x4`, `f32x8`, ...) are in the module
`simd` (spec/modules/simd.md); each lane follows the rules above: int lanes stop, long lanes wrap
(tests/semantics/simd_lanes.fdg).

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
