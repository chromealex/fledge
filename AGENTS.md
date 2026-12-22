# For agents that work on this repository

Fledge is a small compiled language for AI agents. This is its compiler (Rust, `src/`), runtime (`src/runtime.c`),
standard modules (`std/`), spec (`SPEC.md`, `spec/`) and tests. To write programs in Fledge, run `fledge spec`.

## Where things are

| Path | What |
|---|---|
| `src/lexer.rs`, `parser.rs`, `ast.rs` | source to tree |
| `src/modules.rs` | files of a program, `use`, the front end (`Files::front`) |
| `src/check.rs`, `src/check/` | types, names, errors with fixes (`src/diag.rs`) |
| `src/clif.rs` | Cranelift: `run`, `test`, `build` |
| `src/cgen.rs` | C for `build --release` |
| `src/vm.rs`, `vm.c`, `interp.rs` | `--interpret`; `lite.rs` its own program `fledge-interp`, `lean.rs` less of `std/` |
| `src/query.rs`, `mcp.rs`, `outline.rs` | `context`, `query`, `api`, `impact`, `verify`, `rename`, `mcp` |
| `std/NAME.fdg`, `std/NAME.c` | a standard module; its page is `spec/modules/NAME.md` |
| `spec/codes.md` | every error code, with an example that gives it |
| `tests/ok/*.fdg`, `tests/*.sh` | tests; `tests/run.sh` runs all |

## Build and test

```
cargo build --release
bash tests/run.sh            # all; must print "all tests passed"
bash tests/agents.sh         # one script; most take the path of the binary as first argument
```

Unset `ANTHROPIC_BASE_URL` and `OPENAI_BASE_URL` for tests. Tests never call a real LLM provider.

## Rules

- All backends give the same result: a change of semantics goes into `clif.rs`, `cgen.rs` and the interpreter.
- A new error code gets an entry in `spec/codes.md`, and a fix where one is obvious.
- `SPEC.md` is what every user's agent reads: do not grow it. New material goes to `spec/`.
- Every new feature has tests. Never weaken a test to make it pass.
- Run `fledge fmt` on each `.fdg` file you change. No build output or file over 5 MB in git.
- Linux, macOS and Windows must work: guard platform code with `#ifdef`.
- Plain, short sentences in docs, comments and messages.
