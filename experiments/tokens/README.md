# Where Fledge spends tokens, and what would save them

The flagship comparison (bench/flagship) found logscope only 6% smaller in Fledge than in Rust. This
experiment measures where the tokens go, in the programs and in everything else an agent reads, ranks
changes by what they would save on the whole corpus, prototypes the best syntax changes and checks
them with the 20-task agent experiment of experiments/indent (branch claude/exp-indent).

Tokenizers: o200k_base and cl100k_base (gpt-tokenizer, as bench/tokens.cjs). They agree within 0.3
points everywhere below, so the tables show o200k. Claude's own tokenizer was not measured: its
count_tokens API needs an API key, and this machine has none.

Setup: `npm install --no-save gpt-tokenizer` (or NODE_PATH to a node_modules that has it), then

```
python3 experiments/tokens/breakdown.py   # tokens by category and construct -> breakdown.json
python3 experiments/tokens/proposals.py   # savings of each proposal -> proposals.json
python3 experiments/tokens/outputs.py     # SPEC, spec pages, errors, outline, test, fix -> outputs.json
```

Code is counted without comments and blank lines, like bench/tokens.cjs. Comments are 7% of all Fledge
files (208,880 tokens with them, 193,982 without).

## 1. Fledge against Rust and Python

The same programs in the three languages:

<!-- chart: tokens-languages unit=" tok" title="Tokens of the same programs" caption="o200k_base, without comments; 18 December 2026" -->
![Tokens of the same programs](../../bench/charts/tokens-languages.svg)

| programs | Fledge | Rust | Python |
|---|---:|---:|---:|
| logscope (flagship) | 🟢 **5855** | 🔴 6119 | – |
| minidb (bench/big, 9 files) | 🟢 **21217** | 🔴 22501 | – |
| 11 benches (bench/NAME) | 2991 | 🔴 3274 | 🟢 **2404** |
| 51 module benches with all three | 🟢 **5145** | 🔴 8551 | 🟢 **5186** |

🟢 best in row, 🔴 worst in row; values within 3% of each other count as a tie.

Fledge beats Rust by 5–6% on the two big programs and by 40% on the small module benchmarks, where Rust
pays for `use`, `.unwrap()`, `?` chains and crate setup. Python is 20% smaller than Fledge on the
11 benches and the same size on the module benches.

### By category

Every token gets the category of its first non-blank character (lex.py). logscope against Rust, and
the 11 benches in all three languages:

| category | logscope Fledge | logscope Rust | benches Fledge | benches Rust | benches Python |
|---|---:|---:|---:|---:|---:|
| type annotations | 636 | 883 | 168 | 248 | 0 |
| identifiers | 1156 | 1002 | 476 | 513 | 412 |
| calls (name before `(`) | 296 | 432 | 92 | 144 | 114 |
| keywords | 333 | 292 | 179 | 209 | 116 |
| `{ }` | 333 | 252 | 165 | 156 | 0 |
| `( )` | 461 | 593 | 228 | 280 | 249 |
| `[ ]` | 249 | 49 | 67 | 28 | 52 |
| `,` `:` `.` | 581 | 685 | 227 | 293 | 230 |
| operators | 362 | 289 | 336 | 323 | 284 |
| strings, numbers | 597 | 574 | 594 | 604 | 575 |
| Rust only: `;` `&` `::` `'a` `#[...]` | 0 | 250 | 0 | 98 | 0 |
| layout (line breaks, indentation) | 727 | 741 | 424 | 344 | 350 |

What Fledge pays and Python does not, on the benches: type annotations (168 tokens, 5.6%), braces (165,
5.5%), `let`/`var` (most of the 63 extra keyword tokens) and `:` (40). That is the 587-token gap.
Against Rust, Fledge saves on types, sigils, method chains and imports, and pays more for `[ ]`
(map indexing `m[k]`), identifiers and keywords. `let` is the most common keyword in logscope (95 of 333).

### By construct

Each line of code gets one kind (breakdown.py), logscope:

| construct | Fledge tokens | lines | Rust tokens | lines |
|---|---:|---:|---:|---:|
| struct declarations | 722 | 139 | 1020 | 169 |
| struct literals (lines inside) | 722 | 80 | 1026 | 131 |
| let / var | 1090 | 94 | 1111 | 71 |
| assignments | 780 | 72 | 310 | 40 |
| if / else | 410 | 42 | 144 | 13 |
| loop headers | 232 | 26 | 45 | 4 |
| return | 158 | 20 | 102 | 11 |
| call statements, method chains | 371 | 32 | 846 | 82 |
| imports | 15 | 5 | 55 | 8 |
| closing brackets | 213 | 117 | 153 | 100 |

Fledge loses where Rust has `entry().or_default()` and iterator chains: maps of structs need
`if !has(m, k) { m[k] = Acc { a: 0, b: 0, ... } }`, then `let r = m[k]` and one `r.x += ...` per field;
a merge loop is `for k in keys(m) { let v = m[k] ... }`. Those are the assignments, ifs and loop headers
above. Struct declarations and literals are where Fledge wins: no derives, no `String::new()`.

## 2. What would save tokens in programs

`proposals.py` rewrites every Fledge file of the corpus (logscope, minidb, 11 benches, 66 module benches,
164 test files, 31 std files: 193,982 tokens) as if a change existed, and counts again. The rewrites are
regular expressions over formatted code, so they find most places, not all: the savings are lower bounds.


| change | kind | all files | logscope | minidb | benches |
|---|---|---:|---:|---:|---:|
| no spaces around operators (`x=a+b`) | style, legal today | 5.01 | 3.48 | 3.14 | 7.49 |
| indentation instead of braces (experiments/indent) | syntax | 4.3 | – | 4.5 | – |
| `x := e` for `let x = e` | syntax | 0.91 | 1.08 | 0.87 | 0.74 |
| struct literal fields left out are zero: `Acc {}` | syntax | 0.55 | 3.69 | 0.90 | 2.71 |
| method calls for built-ins: `xs.len()` | syntax | 0.54 | 0.67 | 0.46 | 0.37 |
| grouped names: `a, b: long`, `fn f(lo, hi: int)` | syntax | 0.43 | 2.29 | 0.35 | 1.24 |
| last expression of a fn is its value | syntax | 0.33 | 0.32 | 0.42 | 0.23 |
| `x++` / `x--` | syntax | 0.29 | 0.92 | 0.24 | 0.30 |
| `$"a{x}"` for `"a" + str(x)` | style, legal today | 0.23 | 0.05 | 0.31 | 0.40 |
| field-init shorthand: `Point { x, y }` | syntax | 0.12 | 0.10 | 0.58 | 0.13 |
| `if` as a value: `return if c { a } else { b }` | syntax | 0.08 | 0.10 | 0.37 | 0.07 |
| shorter built-in names (`starts`, `read`, `exists`) | library | 0.08 | 0.09 | 0 | 0 |
| `m[k] ??= v` (store when missing) | syntax | 0.06 | 1.69 | 0 | 0 |
| `for k in m` gives keys, `for k, v in m` | syntax | 0.05 | 1.06 | 0 | 0 |
| `for x in a` instead of an index loop | style, legal today | 0.03 | 0 | 0 | 0.23 |
| default arguments (trailing literals) | syntax | 0.01 | 0 | 0 | 0 |
| destructuring `let {a, b} = p` | syntax | 0.00 | 0 | 0 | 0 |

Numbers are % of tokens saved (cl100k within 0.05 points, except tight operators: 5.26%). All syntax rows except `:=` and method calls,
applied together: 1.9% of all files, 10.1% of logscope, 2.8% of minidb, 4.6% of the benches.

The syntax is already close to its floor: no single syntax change saves 1% of the corpus. logscope is the
exception, because it is made of maps of accumulator structs: there zero fields, grouped names,
`??=` and `for k, v in m` together save 9%, and Fledge would be 14% smaller than Rust instead of 4%.

The two big items are not about constructs. Spaces around operators cost 5% (a space before `==`, `<`,
`=` or `+` often makes a separate token). They are legal to leave out today, SPEC.md says so, and
`fledge fmt` keeps whatever was written; but every file of the repo and every agent writes them.
Indentation instead of braces saves 4.3% (experiments/indent, with tabs).

Risk and conflicts of each, ranked by saving on the corpus:

| change | risk to agent accuracy | conflicts |
|---|---|---|
| tight operators | low for reading; models write spaces by habit, so the saving comes only through `fledge fmt` rewriting | none in the grammar; would reformat every .fdg of the repo (a `fmt` decision) |
| indentation | measured: 20/20 tasks, as braces (experiments/indent) | a second block syntax, or a breaking change |
| `:=` | two ways to declare; Go habit | `:` already marks types; low value per token of spec |
| zero fields | a forgotten field becomes 0 silently (today FDG0006); matches Go and the flagship mistake "missing field" | none; fields of struct, enum and fn types still required |
| method calls for built-ins | most familiar to agents (`s.trim()` is FDG0003 today) | SPEC says "no methods"; name clashes with fields (`p.len`) |
| grouped names | low: Go-style, rarely misread | none |
| implicit return | the Rust habit (`no_return` in the flagship mistakes) becomes legal; `if` and `match` arms would also need values | "only calls can stand alone"; a stray value at the end would change meaning |
| `x++` / `x--` | low: the most common habit of C, JS and Java agents, an error today (FDG0002, no fix) | none: `++` is not an operator otherwise |
| field-init shorthand | low (JS, Rust) | none |

## 3. What the agent reads besides the program

`outputs.py` measures the other text an agent reads in a session. Before = integration branch at 3a139f9,
after = this branch.

| what | before | after |
|---|---:|---:|
| SPEC.md (read every session) | 4893 | 4900 |
| a `fledge spec MODULE` page, median of 31 | 580 | 580 |
| error JSON for a mistake, median (36 logscope mistakes of bench/flagship) | 101.5 | 84 |
| error JSON, mean | 133.7 | 88.6 |
| `fledge test` of a tests/ok file, median of 52 | 149.5 | 13 |
| `fledge test` of minidb (13 tests pass) | 217 | 13 |
| `fledge test` of logscope with one failing test | 97 | 53 |
| `fledge outline` of minidb (9 files; the files are 23,382) | 3682 | 3612 |
| `fledge fix` output, median | 16 | 16 |

<!-- chart: tokens-outputs unit=" tok" title="Tool output an agent reads" caption="o200k_base; before = 3a139f9, after = claude/tokens; 18 December 2026" -->
![Tool output an agent reads](../../bench/charts/tokens-outputs.svg)

| | before | after |
|---|---:|---:|
| error, median | 🔴 101.5 | 🟢 **84** |
| error, mean | 🔴 133.7 | 🟢 **88.6** |
| test report, median | 🔴 149.5 | 🟢 **13** |

What changed (committed on claude/tokens, no language change):

- An error names its `file` only when it is not the main file. Before, a program that used a standard
  module (most real programs) named the main file twice: once in front and once in every error.
- `end_line` is left out when the place ends in the line it starts in (nearly always).
- An error without a fix that repeats one before it (same code, message, file) is folded into
  `"more_lines"` of the first.
- A variable of a `T!` or `T?` used as a `T` gives one error, with the advice, instead of one per use.
  The flagship mistake "unhandled error" (a missing `?`) went from 1,167 tokens and 15 errors to 98 tokens
  and one error.
- Runtime errors leave out the main file's name too.
- `fledge test` lists only failing tests; `--all` lists every test. Tests name their file only when it is
  not the main file.
- `fledge outline` indents struct members with a tab.

SPEC.md grew by 7 tokens (one line). What could still shrink it: the error-code table is 700 of its 4,893
tokens; an agent gets the code with a message anyway. RULES.md says new codes go there, so moving it to
spec/errors.md is the owner's call. The module pages are already capped at 600 tokens.

The error format could shrink further with a place like `"at":"240:8-30"` instead of `line`, `col` and
`end_col` (median 75 instead of 84), but that changes the field names that tools read; not done.

## 4. Prototype and agent accuracy

Branch **claude/tokens-syntax** (on top of claude/tokens; not for merging without a decision) implements
the four lowest-risk syntax proposals: zero fields, field-init shorthand, grouped names and `x++`/`x--`.
tests/ok/compact_syntax.fdg covers them in all modes (JIT, interpreter, release build). Together they save
1.4% of the corpus, 7.0% of logscope, 2.1% of minidb, 4.4% of the benches.

The 20 tasks of experiments/indent were run again in the compact syntax (eval/): minidb rewritten by
eval/compact.py (and checked: same output, same 13 tests), SPEC.md with four added lines
(eval/spec_compact.md), each task done once by a fresh general-purpose subagent (Claude Opus 5.5)
that could only read and write files, exactly as in experiments/indent (same TASK.md text, same hidden
acceptance tests). The checker (eval/run.py) uses the compiler of claude/tokens-syntax. The braces
column is the run of experiments/indent (same tasks and model, same day), not run again. No LLM provider
was called from code: the agents were subagents of this session.

<!-- chart: tokens-eval-agent unit=" tok" title="Agent tokens, sum of 20 tasks" caption="Claude Opus 5.5 subagents, 1 run each; 18 December 2026" -->
![Agent tokens, sum of 20 tasks](../../bench/charts/tokens-eval-agent.svg)

| | braces (today) | compact syntax |
|---|---:|---:|
| agent tokens, sum of 20 runs | 1770380 | 1803252 |

| | braces (today) | compact syntax |
|---|---:|---:|
| compiles at first try | 20 / 20 | 20 / 20 |
| all checks pass at first try | 20 / 20 | 20 / 20 |
| program the agent reads (9 files, o200k) | 23,828 | 23,398 (−1.8%) |
| tokens of the answers (files written) | 111,472 | 109,246 (−2.0%) |
| agent tokens, median run | 81,873 | 82,363 |
| tool calls, sum | 138 | 148 |
| wall time, sum | 1,399 s | 1,387 s |

Accuracy is unchanged: every answer compiled and passed at the first try. In the lines they added, the
agents used `x++` 4 times and wrote `+= 1` twice, and grouped parameter names 6 times; one agent (t12,
rename a field) noticed that a struct literal leaves the field out and so needed no change. The agent
totals differ by +1.9%, less than the spread between runs of one task (−5,500 to +16,300 tokens; t12 took
an extra rewrite), so the 2% saving on the code does not show in what a whole run costs: most of an agent's
tokens are its system prompt and the files it reads again on every turn. Two agents broke the "Read and
Write only" rule (one Edit of their own output, one no-op Edit of an input).

## 5. Decisions for the owner

Syntax (on claude/tokens-syntax, unmerged):

1. zero fields in struct literals: 0.55% of all code, 3.7% of logscope; accuracy unchanged in the eval.
2. grouped names `a, b: T`: 0.43%, 2.3% of logscope.
3. `x++` / `x--`: 0.29%, and a common habit stops being an error.
4. field-init shorthand: 0.12%, 0.6% of minidb.

Not prototyped, ranked: implicit return (0.33%), `m[k] ??= v` and `for k, v in m` (small on the corpus,
1.7% and 1.1% of logscope), method calls for built-ins (0.54%, but against "no methods"), `:=` (0.91%,
a second way to declare). Default arguments and destructuring save nothing measurable here.

Formatting (no grammar change, but every file): `fledge fmt` could remove spaces around binary
operators, 5% of all code, the largest single saving found; together with indentation (4.3%) the two
are worth more than all syntax proposals together.

## 6. What went into 1.0 (claude/tokens-2)

The owner took `x++`/`x--`, grouped names and field-init shorthand; zero fields were dropped.
`fledge fmt` now writes binary operators without blanks (`+ - * / % == != < > <= >= && || ?? & | ^ << >> ..`
when a value comes before them); blanks stay around `=`, compound assignments, `=>`, `->`, after `,`, and in
`a- -b`. Measured per operator group on the corpus (o200k_base): comparisons 1.8%, `+ -` 0.6%, `* / %` 0.6%,
the rest 0.3%; `=` would be 1.3% more and `->` 0.65%, kept for reading. On all 299 .fdg files of the
repository the reformat saves 4.3% (199995 to 191445 tokens; cl100k 4.5%); the ten benchmark programs
2290 to 2174 (5.1%), logscope 5855 to 5747 (1.8%), the five shaders 1 to 9%.

Error places are one string, `"at":"240:8-30"` (`240:8-241:3` across lines, `240` for runtime errors), instead
of `line`, `col`, `end_line`, `end_col`. On the 35 logscope mistakes that are compile errors (the 36th, `x++`,
is no longer one) the median message goes from 84 to 75 tokens, the mean from 89.6 to 81.7
(outputs_at.json, measured on the source before the reformat, so the same mutations apply).

## Files

- lex.py: categories of characters for Fledge, Rust and Python; corpus.py: the files; toks.py, tok.cjs: tokenizers.
- breakdown.py → breakdown.json; proposals.py → proposals.json (`--show NAME` prints the rewritten places);
  outputs.py → outputs_before.json (`--fledge` with the 3a139f9 compiler), outputs_after.json, outputs_at.json.
- eval/: tasks.py and golden.txt from experiments/indent, compact.py, spec_compact.md, run.py
  (`prepare`, `check`), record.py, summary.py → results.json; results_exp_indent.json is the braces run.
  runs/*/compact-1 keep the answers (out/NAME.fdg.txt) and results; corpus/ is minidb as NAME.fdg.txt
  (tests/fmt.sh checks every tracked .fdg); `run.py prepare` makes in/ again.

Known problem, not from this branch: tests/modules.sh "test of all files" fails on 3a139f9 too
(tests/ok/sizes.fdg "arithmetic is done in full" fails when tests/ok/values.fdg is in the same program:
a `[u32]` item is then read as int).
