# Rattle beside our tables

**Status: not checked by Rattle's compiler yet. It has not read any of these files.** No number from here belongs in
another README, table or chart until `results.json` exists and says that the program was accepted and its output right.

[Rattle](https://github.com/anthropics/rattle) (Anthropic, Apache-2.0, a research preview) is a language with Rust's
syntax whose builds prove that a program is safe. We compare tokens, lines and mistakes found at compile time. There
are no run times: it runs only on x86-64 Linux, and the Mac of our tables would have to emulate that.

## What stands beside what

- **The Rust dialect stands beside the ordinary languages.** Rattle takes ordinary Rust in a `.rs` file; overflow and
  a bad index panic, and no contract is written. So the programs are the Rust ones of our tables, unchanged, and the
  token counts are **the same as Rust's by construction**. That is the result, not a shortcut. The build file is
  counted apart.
- **A proved version is a separate note.** It also says that the answer is right, which no other program in the tables
  does, so its tokens can't be compared with theirs. `proved/fib` is a draft whose proof is still open.

Programs: the ten of the main README (collatz, fib, matmul, nbody, pipeline, sieve, sort, text, trees, words), the
four of `bench/threads` that use only the standard library (psum, pmap, ptree, pipe with `mpsc`), and `logstat.rs`,
written for this, with the mistakes of `bench/zero/repair`.

Left out, because Rattle has no packages and no procedural macros: logscope (serde, regex, csv, rusqlite, rayon), the
rayon and crossbeam rows, and the programs of `bench/modules`.

The token table of `bench/threads` does not count in o200k_base: it uses the rough count of `bench/modules/common.py`.
A Rattle column there has to use that count too (psum 323, pmap 298, ptree 378, pipe 337, as Rust), not the numbers
that `bench.py tokens` prints for those four.

## Mistakes

`mutations.py` puts the mistakes of `bench/zero/repair` into `logstat.rs`: 23 of 29 exist there, and the others say why
not. `control.json`, if present, is what **rustc** says about the same files. It is a guess for Rattle and no more.

## Running it

    python3 bench/rattle/bench.py tokens     # works without Rattle
    python3 bench/rattle/bench.py control    # rustc on this machine: expected.json, control.json
    bash bench/rattle/vm/vm.sh               # the steps in the Linux VM

The VM scripts are EXPERIMENTAL: they have not run yet, and their paths are those of one Mac.

`rattle build --unproved` is enough for tokens and mistakes: it skips only the proofs. `vm.sh prove` is needed to say
"proved safe". The compiler has no release, so the VM builds it from commit 3237c149.

`vm/guest/bootstrap.sh` follows Rattle's own `bootstrap.sh` (Copyright 2026 Anthropic PBC, Apache-2.0), and the build
file in `bench.py` its `tests/outside`. The rest is ours.
