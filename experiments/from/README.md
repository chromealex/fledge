# Moving to Fledge from other languages: validation

The pages are spec/from/*.md (`fledge spec from-python` and so on), each under 700 tokens (o200k, `node tokens.cjs`
with NODE_PATH at gpt-tokenizer). tests/fix_from.sh checks that every Fledge span on them compiles, that every habit
fails to compile, and that its `fix` column says truly whether `fledge fix` repairs it (tools/from_check.py).

## Method

For each language, src/ holds a realistic program of about 100 lines (85 to 128) and expected/ its output, from
running the original (Go has no compiler here: expected/words.txt is from a Python twin of it). A fresh agent with
no other context got only SPEC.md, the page of its language, the source, the expected output and the fledge binary,
and was told to write the whole port before compiling, then count fix rounds and output rounds (prompt.txt).
ports/ holds the final ports; tests/fix_from.sh runs them against expected/.

## Results

| Language | Program | First try compiles | Fix rounds | First output correct | Final correct |
|---|---|---|---|---|---|
| Python | orders.py: parse, validate, totals | yes | 0 | yes | yes |
| JavaScript | logs.js: access-log stats | yes | 0 | yes | yes |
| Rust | ledger.rs: accounts, enum errors | yes | 0 | yes | yes |
| Go | words.go: goroutines, word counts | yes | 0 | yes | yes |
| C# | Grades.cs: LINQ, records, exceptions | yes | 0 | yes | yes |
| Java | Library.java: classes, streams, exceptions | no, then yes | 1, then 0 | yes | yes |
| C | maze.c: BFS on a grid | no, then yes | 1, then 0 | yes | yes |
| Lua | quest.lua: metatables, pcall | yes | 0 | yes | yes |
| PHP | cart.php: classes, exceptions, sprintf | yes | 0 | yes | yes |
| Swift | todo.swift: enums, throws, value types | no, then yes | 1, then 0 | yes | yes |
| Ruby | events.rb: Struct, blocks, rescue | yes | 0 | yes | yes |

Round 1: 8 of 11 compiled on the first try; every port printed the expected output at once. Round 2 (after the
changes below, only the three that failed): 3 of 3 compiled first try. No agent needed `fledge fix`.

## What the agents stumbled on, and what changed

- C: `-> Maze!int` with `fail(-1)` (FDG0006): int error codes. c.md: errors are a str or an enum, not int.
- Swift: `match` as the body of `(a, b) => match ...` (FDG0002). swift.md: match is a value only after `=` or
  `return`; also that structs, arrays and maps are shared (`var q = p` is the same struct), which the program relied on.
- Java: `var r: ! = none` to keep an error-only result (FDG0006). SPEC: `if let _ = f()` for `-> !`.
- All: the type of `e` in `else e` (SPEC: a str, or your E); `const` with a map or array (SPEC: only numbers, str,
  bool, else a fn that returns it); format specs and padding (SPEC: there are none). Rust: failing with an enum
  (`fail(Frozen(id))`). Go: `wait(t)` gives the result.
- Still guessed, not added (no room under 700 tokens, or a missing feature rather than a doc gap): padding and
  `%02d` (every agent wrote a pad helper), `round` is `math.round` (C#'s banker's rounding), `isdigit`, `strings.Fields`,
  `Trim(s, cutset)`, stderr output, copying a struct, nested functions, struct-like enum variants, tuples, sorted sets.
