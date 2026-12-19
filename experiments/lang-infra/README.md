# lang-infra: globals, reflection, conditional compilation (AIVERSE gaps 6 and 9)

Branch claude/lang-infra. All three are EXPERIMENTAL language changes, kept on the branch for the owner's decision.
Machine: Apple M3 Ultra, macOS 15.6, 2026-12-18. Tokens: o200k_base (bench/tokens.cjs's tokenizer), whole files.

## 1. Globals (spec/globals.md)

- Syntax: top-level `var x = 0`, `let t = make()`; a type when the value does not show it.
- Set once, in order: one function per file, called first in `main` and every test; used files first. Reading a
  global before it is set, also through calls, is FDG0020 (checked on the call graph after type checking).
- Threads: globals belong to the main thread. `parallel` code and `spawn`ed functions (and what they call) that
  touch a global are FDG0012. Copy into a local first; the existing race checks then apply.
- Memory: all globals are fields of one struct allocated once by the runtime (`tn_globals`, a load of a static in
  release builds). To own.rs and the regions a store into a global is a store into older data: a function or loop
  that stores into a global does not free what it made (sound, but a long-running loop that replaces values keeps
  them, as for any long-lived container; gap A).
- Backends: one new builtin (B::Globals) in clif, cgen and interp; nothing else.
- Open: globals in embedded programs (spec/embedding.md) are not set unless the host calls `main` first; handles
  (`atomic`, `mutex`) as globals shared with threads are refused like everything else.

## 2. Reflection (spec/modules/reflect.md)

- `use reflect`: `reflect.id(T)`, `name(T)`, `fields(T)`, `types(T)` are constants the checker makes (id: FNV-1a 64
  of the shape: names, fields and types, nested types included; stable across runs, modes and machines).
- `reflect.encode(x) -> [u8]`, `reflect.decode(T, bytes) -> T!`: made per type by src/derive.rs, the json derive
  mechanism, as plain Fledge; unused types generate nothing. Little-endian, no field names (the id is the schema).
- json now writes and reads enums with values (`{"Circle": [2.5]}`) and `T?` (`null`).
- No syntax change; the only new names are those of the module.

## 3. Conditional compilation (spec/conditional.md)

- `target.os`, `target.arch`, `feature("x")`; flags `--feature a,b`, `--target-os`, `--target-arch`.
- Top-level `if` on those names holds items; only the taken branch's items exist (others are parsed only).
- In functions an `if` on a condition known at compile time (literals, consts, target, feature) drops the other
  branch before checking, so it may call platform-only functions. `const` takes target/feature.
- FDG0021 for unknown `target.` names, other names in a top-level condition, `feature` without a literal.
- Open: compile-time evaluation of functions (`const T = make_table()`) is not done; a `let` global computed at
  start covers tables today.

## Token cost (o200k)

| What | Tokens |
|---|---:|
| spec/globals.md | 548 |
| spec/conditional.md | 610 |
| spec/modules/reflect.md | 593 |
| SPEC.md growth (3 lines + 2 error rows, net) | 113 |
| state passed in a context struct (counter, log, cache) | 113 |
| the same with globals | 82 (-27%) |
| hand-written binary encode/decode of a 5-field entity with a nested struct and an enum | 744 |
| the same with `reflect.encode` / `reflect.decode` | 122 (-84%) |
| platform function + trace flag in C++ `#if` / `if constexpr` | 95 |
| the same in Fledge (top-level `if`, `feature`) | 83 |

## Small-agent accuracy test

A small model (Haiku) got SPEC.md and the three new pages, and wrote six programs without a compiler (two per
feature: counters and an ordered initialiser; reflect name/fields/encode/decode of a struct and of an enum array;
a platform `if` chain with a feature const; a feature-only function called from a feature `if`).
Result: 6 of 6 compiled and printed the expected output on the first try, also with `--feature verbose` and
`--feature debug`.
