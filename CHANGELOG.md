# Changelog

## 1.0

### Performance and size (claude/final-tuning)

- Built programs drop runtime code they do not use (`-dead_strip`, `--gc-sections`): hello world and fib are about
  52 KB instead of 180 KB, a program with regex 105 KB instead of 216 KB.
- Release builds keep the runtime as a clang precompiled header in the build cache, and the compiler's version:
  a rebuild after a change is about twice as fast. The first build of a program is as fast as before.
- `regex`: groups by a bounded backtracker, search from an inner literal: captures 2x, replace 2.5x faster.
- `terminal`: `progress` and `strip` in C: progress 5x, style 1.3x faster.
- `math.sin` and `math.cos` are pure for the C compiler (computed once for equal calls): trig 1.4x faster in
  release builds, with the same bits in every mode.
- Calls of C functions with `str` parameters: one call to copy each text (`fledge run`: 23 -> 9 ns a call).
- The arena of a thread is one thread-local struct (fewer lookups of thread-local variables on macOS).
- `link "z"` and other libraries in usual places no longer run pkg-config before `fledge run`: 70 ms less start-up.
- `image`: PNG reading inflates with the system's zlib (2x faster), JPEG decoding uses stb's NEON code on ARM64
  (1.3x faster), and PNG files are written by Fledge's own encoder: 5 times as fast as before.
  **PNG files are about 10% larger than before** (29.8 MB instead of 27.8 MB for a 4000 x 3000 photo), as with
  the default of Rust's `image` crate, which makes the same trade.
