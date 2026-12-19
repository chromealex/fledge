# A Fledge compiler in Fledge: estimate and probe

19 Dec 2026, 12:38-13:02 MSK. Base: main at 8525bf5f. Nothing landed or pushed.
Labels: **measured** (run here), **read** (from the source, git or the repo's own docs), **guess** (judgement).

## 1. Recommendation

Ship 1.0 with the Rust compiler. Start (c) now with two or three agents as the first stage of (b), not as a release gate,
and ship (b) in 1.x once it passes everything the Rust compiler passes.
Reason: porting looks feasible, but a second compiler is a new source of bugs at the moment the plan calls for a
freeze, and the language still changes daily. Three things should be settled first: section 6, items 1 to 3.

| option | Rust lines to port | days (guess) | 1.0 date if it is a gate | main risk | compile speed |
|---|---|---|---|---|---|
| Rust in 1.0, self-hosting in 1.x | 0 before 1.0 | 0 before 1.0 | 28-31 Dec, unchanged | the owner's wish is met later | unchanged |
| (c) subset that compiles itself | 6-9k (guess) | 2-4, 2-3 agents | not a gate; 1-3 Jan if made one | becomes a demo nobody maintains | not shipped |
| (b) front end + C backend | 24-31k | 6-12 | about 2-10 Jan | two checkers that must agree | release: little change; check/run: open |
| (a) everything | about 50k, plus a JIT replacement | 14-28 | about 8-25 Jan | own JIT, or Cranelift stays and Rust with it | JIT likely worse at first |

The dates add 1-3 days to the work for the freeze, 27 h of fuzzing and repairs, and assume a start today.

## 2. What has to be ported (read; `wc -l` at 8525bf5f, comments included)

| group | lines | files |
|---|---:|---|
| front end | 19,094 | lexer, parser, ast, diag, modules, names, stdlib, cfg, check + check/*, conc + conc/*, contracts, derive, foreign, iface, caps, values, outline, export, lift |
| C backend | 5,202 | cgen, fast, inline, own, cache, debuginfo, native |
| packages, cross, wasm, js | 3,313 | pkg, cross, wasm, js |
| shaders | 5,628 | shader/* |
| the rest | 16,946 | clif, vm, interp, jit, embed*, lsp, dap, fmt, repl, hot, bind*, winmd, prop, explain, main, lib |

- (b) is front end + C backend = 24.3k. Add pkg (2.5k) to build programs with packages, and part of main and shader
  lowering (modules.rs calls shader::lower for programs that use it). That gives the 24-31k range.
- Coupling: modules.rs runs nearly every front-end pass; fast.rs uses cgen's types; clif, interp and conc use cgen helpers.
- If JIT, VM and LSP stay in Rust, the Rust front end stays too. (b) therefore removes no Rust front-end code: it adds a
  second one. This is its largest lasting cost.
- Fledge lines: 1.3-1.6 times the Rust lines (measured on the probe), so (b) is about 32-50k lines. Tokens are about equal.
- The sources name 55 different FDG codes (codes.md has 64 entries), fewer than the 100 in the task. The work is in the
  texts: about 507 places make an error and 170 attach a fix (grep counts, approximate).

## 3. Days: what they rest on

Read from git: src/*.rs grew 9.5k to 25.4k lines between 18 Dec 00:00 and 06:00 (about 2,600 net lines/h, whole team),
27.8k to 37.6k from 12:00 to 21:00 (about 1,100/h), and 0 to 50.2k in 41 h including an overnight stop (about 1,200/h).
In the last day src changed by +11,272 -1,139 lines. 54 of 415 commits to src mention a fix.

Measured: lexer plus expression parser (about 1,250 Rust lines) took about 10 minutes from the start of the code to
identical output on all repo files, and 23 minutes for the whole task. This is one agent on the easiest, most self-contained part; do
not multiply it out to check.rs.

Guess for (b): 1.5-3 days to write 24-31k lines if most of the team does it, then 3-6 days for identical diagnostics and
differential testing, plus slack because the machine is shared (load 85-105 throughout the probe).

- Serial: ast and shared types first; then the core of check.rs (4,954 lines around one Checker struct); then self-compilation.
- Parallel: parser statements, modules/names, contracts, derive, foreign, caps, conc, and the C backend. The C backend can
  start early if the Rust compiler writes its checked tree to a file; the generated C can then be compared byte for byte.
- stage2 == stage3 byte for byte needs fixed output order. Fledge maps keep insertion order, which helps.

## 4. The probe

Ported: lexer.rs completely (lexer.fdg), and the expression parser with Fledge's own type syntax (parser.fdg). Left out of the
parser: types in other languages' style (`Vec<T>`, `Option<T>`, `int[]`), statements and items.

Checks against the real Rust code (measured):

| input | result |
|---|---|
| all 462 .fdg files, 534k tokens | identical; floats compared by value (`1e-05` and `1e-5`) |
| 37,189 expressions from those files | identical trees, places, errors and fixes |
| 4,000 broken files, 1,709 lexer errors | identical |
| 60,000 broken expressions, 39,555 errors | 16 output lines differ |

The differences I looked at (11 of the 16) are of two kinds: Rust prints the float 1.0 as `1` in a message, and the port treats every
non-ASCII character after a bad 'ab' as a letter. Both inputs crashed the Rust lexer or the port at first; the Rust
panic was patched on my side before this comparison (section 5).

| size | Rust | Fledge |
|---|---|---|
| lexer: lines / rough tokens | 462 / 6,004 | 756 / 6,308 |
| expression parser (Rust parts picked by hand, so approximate) | 790 / 11,004 | 1,019 / 9,315 |

Speed (measured; Apple M3 Ultra, load about 94-106, 6 interleaved rounds, each the best of 40 or 30 passes; not a clean
`job --bench` run):

| work | Rust | Fledge release |
|---|---|---|
| lex 2.3 MB | 24.9-26.1 ms | 17.9-18.1 ms (about 0.7x) |
| lex + parse 37,189 separate expressions | 29.2-30.2 ms | 39.3-43.8 ms (about 1.35x) |

- The lexers do not do identical work: Rust allocates and frees each text, Fledge uses its arena and one token array.
- The parse row is unfair to Fledge: its version builds the keyword map and mark table again for each expression and prints
  some errors. A fairer run (100 expressions at a time) was written but waited over 6 minutes in the build queue, and I dropped it.

Peak memory (measured):

| work | Rust | Fledge |
|---|---:|---:|
| lex all files once | 27.5 MB | 29.3 MB |
| lex them 40 times in one process | 53 MB | 1,003 MB |
| lex one 2.3 MB file once | 58.6 MB | 31.3 MB |
| parse the expressions once | 3.8 MB | 132 MB |
| parse them 30 times | 8.6 MB | 3,864 MB |

## 5. Bugs and memory finding (all sent to main)

1. Compiler panic: `fledge check` on an unclosed `${` in a backtick string, src/lexer.rs:378. The coordinator confirmed it;
   hardening repairs it in main. Program: `fn main() {`, ``print(`${`)``, `}`.
2. The literal `1e400` is accepted as inf, while `f64("1e400")` stops with FDG1015. Possibly intended.
3. **Memory is not freed when a helper fills a struct made in a loop round.** gaps/rb.fdg peaks at 841 MB; the same loop with
   a plain array, gaps/ra.fdg, at 21 MB. Variants rc, rd, re grow too. I have not found the cause. Passed to memory-footprint.

How much item 3 matters: it is the normal shape of a compiler (one context passed to every function).
- One run: can live with it. A single pass of the lexer needs about what Rust needs. Passes that make much temporary data
  would keep it all: the 132 MB above is mostly the tables rebuilt per expression (my reading, not separately measured).
- Language server, watch, embedding: cannot. The probe keeps about 25 MB more for each pass over 2.3 MB of source, for tokens alone.
So it is a prerequisite for (a), and for any long-running use. For (b) and (c) as one-shot compilers it is strongly advisable.

## 6. What Fledge lacks for this (each tried; programs in gaps/)

1. Memory, as above.
2. Threads cannot change a tree they own. The Rust checker writes types into each function's tree on all cores. Fledge refuses
   this (par_mut.fdg, par_ast.fdg, FDG0011). Building a new typed tree per function and storing it in a slot works (par_tree.fdg),
   at the cost of more memory and a different checker design.
3. Module-level tables cannot be read inside `parallel` (globalpar.fdg, FDG0012); pass them in, or copy them to a local.
4. No nested patterns and no conditions in match arms (nested.fdg, guard.fdg). src has about 800 arms with an `if` and 700 `matches!`
   (grep, approximate). This is the main reason for the extra lines.
5. `T?!E` is refused (optres.fdg): a parser function that may find nothing or fail needs a wrapper struct.
6. An error must be a str or an enum, so a Diag struct needs a one-variant enum (errstruct.fdg).
7. Map keys cannot be structs (structkey.fdg); Rust uses tuple keys in about 15 places.
8. No "does this text start here" without a copy: `starts_with` has no offset (starts_at.fdg). Also `any` does not take a str.
9. No multi-statement inline functions, tuples or methods. Awkward, not blocking.

What fits well: enums that hold themselves, shared structs as a `&mut self` context, `?`, generics with function values (`inside[X]`),
and value structs for tokens. No index-based tree was needed. The Rust code uses no Rc or RefCell, so there is no cyclic graph
to redesign. It has 14 uses of Arc, 81 of dyn and 16 of macro_rules (grep). Trees 20,000 levels deep were walked in parallel
code without trouble; starting clang through `process` works.

## 7. Compile speed

- Release build of the probe (1,900 lines, measured once, loaded machine): 1,546 ms, of which clang 1,250, C text 186, link 93, check
  35 (5-6 ms in four of five later checks). A front end twice as slow would hardly show here.
- `check` of 100k lines (measured, 6 runs): 184-318 ms, of which parse 11-16 ms, functions 29-42, race check 76-196.
  `time` gives about 0.47 s of CPU for 0.19-0.32 s of wall time. A Fledge front end without parallel checking could
  therefore be about 1.5-2.5 times slower on `check` (derived from those figures, not tried).
- At 1M lines bench/scale/README.md gives check 1.7 s and JIT run 5.5 s. These are the numbers a port has to hold.
- Not known: the speed of a Fledge checker. The probe covers lexing and parsing, a small part of `check`.

## 8. Risks

- Two compilers: value structs, the race check, contracts and the rev2 merge are landing now, and each change would be made
  twice. A port of a moving target also has to chase it.
- Fuzz and freeze: with (a) or (b) as a gate, the 27 h of fuzzing only count on the new compiler, so they start after the port.
- Miscompiles can now come from the compiler compiling itself. Comparing stages and comparing with the Rust compiler are both needed.
- New platform: needs a released binary, or committed generated C. Committed C is large and hard to review, but builds with clang alone.
- Packaging: (b) ships two programs or one that links both.
- Trust: a self-hosted binary needs a documented chain. Keeping the Rust compiler as an independent builder gives a real check.

## 9. What the project gains

- A large real program in Fledge; the existing docs put the largest hand-written one at about 3k lines. 23 minutes of porting already
  found a panic and a memory problem that matters to any long-running program.
- A strong test: stage2 == stage3, and a second implementation to compare with.
- A credible claim about the language. Dropping Rust from the build comes only with (a).

## 10. Can (c) be the first stage of (b)?

Yes, on three conditions: the lexer, parser and tree are ported whole; the checker keeps the Rust structure and answers
"not supported yet" instead of taking shortcuts; output is compared with the Rust compiler from the first day. Plain C output for the subset
would be replaced in part when fast.rs and own.rs are ported.

## 11. Least sure of

1. The length of the diagnostics tail: it is a guess, and the largest part of (b).
2. Speed and memory of a Fledge checker that builds new trees.
3. How fast check.rs can be split between agents.
4. The size of (c): I did not work out the exact subset.

## Files

lexer.fdg, parser.fdg, dump.fdg (driver), lexdump.rs and rust-side.patch (Rust side), cmp.py, mutate.py, gaps/ (small programs).
`dump` was built before the last edit of dump.fdg, which only silences errors in bench-parse.
