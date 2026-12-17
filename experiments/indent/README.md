# Braces or indentation? An experiment

Question: do the block braces of Fledge waste tokens, and would an indentation-based syntax (as in Python)
help or hurt AI agents that write it?

This is an experiment only. The language, the compiler and SPEC.md are unchanged; the indentation variant
exists only as a converter.

## The indentation variant

`convert.py to-indent` turns Fledge into the variant, `convert.py to-braces` turns it back:

- a block opens with the line break and a deeper indent: `if x > 0 {` becomes `if x > 0`;
- a line that is only `}` disappears; `} else {` becomes `else`, `} else if c {` becomes `else if c`,
  `} else e {` becomes `else e`;
- everything else stays as it is: one-line blocks `if x { return 1 }`, `Nil => {}`, struct and map
  literals, and lambda blocks `x => {...})`.

Only the blocks of `fn struct enum test if else while for match` and match arms (`=> {`) are converted,
and only when the block has a body and its `}` stands alone. Back to braces, a line opens a block when
the next non-blank line is indented deeper and the line does not end with an open bracket, a comma or a
binary operator. That is Fledge's own rule for continuing a statement on the next line, so the variant
needs no new rule.

**No colon at the end of the header.** Python's `:` costs one token per block. On all 64 files it added
69 tokens (+0.1%), which buys nothing: the deeper indent already marks the block, and Fledge never puts a
statement on the header line after an indent block. So the variant has no colon. `--colon` gives the
colon form for comparison.

**Round trip.** `verify.sh` takes every .fdg file of the repo (tests, tests/modules, tests/ffi, bench,
bench/modules, std) and the 2,900-line database program minidb from `bench/big/fdg` on
origin/claude/build-speed, copied to `corpus/` (64 files, 8,194 lines). For each file it converts
braces → indent → braces, with and without colon. **All 64 files come back byte for byte identical.**
`fledge check` and `fledge test` on the round-tripped copies give the same JSON as on the originals, for
the 22 tests/ok files, the module tests and minidb (25 of 25).

## Tokens

`tokens.py` counts every file as it is, with its comments, because that is what an agent reads and
writes. It uses o200k_base (`gpt-tokenizer`, as in bench/tokens.cjs) and cl100k_base. Claude's tokenizer
could not be measured: the count_tokens API needs an ANTHROPIC_API_KEY, which this machine does not
have. Claude's tokenizer is different, so its numbers will differ a little.

Two spaces of indentation give exactly the same counts as four spaces in both tokenizers: a run of
spaces is one token either way. So the tables show 4 spaces and tabs only.

<!-- chart: indent-tokens unit=" tok" title="Tokens of all Fledge code, o200k_base" caption="64 files, 18 December 2026" -->
![Tokens of all Fledge code, o200k_base](../../bench/charts/indent-tokens.svg)

| files | braces, 4 spaces | braces, tabs | indent, 4 spaces | indent, tabs | indent + colon, 4 spaces |
|---|---:|---:|---:|---:|---:|
| tests (32 files) | 🔴 41724 | 39895 | 🔴 40550 | 🟢 **38625** | 🔴 40582 |
| bench (18 files) | 🔴 3076 | 🔴 2993 | 2934 | 🟢 **2833** | 2935 |
| std (5 files) | 🔴 8094 | 🔴 7933 | 7770 | 🟢 **7531** | 7782 |
| minidb (9 files) | 🔴 23836 | 🔴 23390 | 🟢 **22757** | 🟢 **22123** | 🟢 **22781** |
| **all 64 files** | 🔴 76730 | 74211 | 74011 | 🟢 **71112** | 74080 |

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

cl100k_base gives nearly the same totals (all files: 76718 braces, 73920 indent, 71013 indent with tabs).

Savings per file against braces with 4 spaces (64 files, o200k_base; cl100k_base within 0.3 points):

| change | median | quartiles | min | max |
|---|---:|---:|---:|---:|
| indentation instead of braces, both with 4 spaces | 3.7% | 2.7–5.3% | 0.8% | 15.4% |
| indentation instead of braces, both with tabs | 4.3% | 2.9–6.2% | 0.8% | 16.7% |
| indentation and tabs together | 8.0% | 6.5–10.1% | −1.1% | 23.1% |

Lines: 8,194 → 6,819 (−17%); minidb 2,912 → 2,367.
The token saving is much smaller than the line saving, because a `}` line costs only 1–2 tokens (newline
and indentation are often merged with it) and ` {` at the end of a header is a single token.
Files full of one-line tests and constants save least; deeply nested code (exec, parser, plan) saves most:
plan.fdg 4785 → 4507 tokens (−5.8%), main.fdg (one big string list) 2734 → 2709 (−0.9%).

## Agent accuracy

Setup (eval/): 20 realistic tasks on minidb (eval/tasks.py), each done once with braces and once with
indentation, by a fresh general-purpose subagent (Claude Opus 5.5) with nothing but a folder holding the
spec (SPEC.md for braces; eval/spec_indent.md for the variant: the same text with its code examples
converted and one paragraph on blocks), the 9 program files in that variant, and TASK.md. The agent could
only read and write files, not compile or run. It wrote the complete changed files to out/.

The checker (eval/run.py) converts indent answers back to braces with convert.py, then runs
`fledge check`, `fledge test` (the program's own 13 tests and any the agent added), a hidden acceptance
test per task that the agent never saw, and, where the behaviour must not change, compares the whole
output of `fledge run main.fdg` with the original (401 lines). Before the runs, every hidden test was
checked to fail on the starting code, and the bug-fix and diff tasks were checked to pass with the right
answer. Up to 3 fix rounds with the JSON errors fed back were planned (line numbers mapped back to the
indent file); none was needed.

Tasks: 6 features (OFFSET; BETWEEN with its precedence; an ENDS operator through lexer, parser, planner and
executor; "1 row"; a table list in "unknown table" errors), 5 planted bugs (LIMIT loop off by one, MAX
compared to the minimum, lost `>=` in the lexer, cents padding, and a `push` one nesting level too deep in
the join loop), 3 refactors (merge two helpers, extract a function, rename a field), 2 edits deep inside
nested blocks (AVG rounding in an `else if` chain in a loop, doubled quotes in the string lexer), 2 given
diffs to apply (one adds an `else if` branch), 1 move of code into another nesting level, 2 new tests.

| | braces | indentation |
|---|---:|---:|
| compiles at first try | 20 / 20 | 20 / 20 |
| all checks pass at first try | 20 / 20 | 20 / 20 |
| fix rounds needed | 0 | 0 |
| stray `}` lines in the indent answers | – | 0 |
| program the agent reads (9 files, o200k) | 23,828 | 22,751 (−4.5%) |
| tokens of the answers (files written, o200k) | 111,472 | 109,564 (−1.7%) |
| same, the 19 tasks where both wrote the same files | 99,454 | 94,240 (−5.2%) |
| agent tokens, sum of 20 runs | 1,770,380 | 1,787,207 (+1.0%) |
| agent tokens, median run | 🟢 **81,873** | 🔴 85,940 |
| tool calls, sum | 🟢 **138** | 🔴 150 |
| wall time, sum | 1,399 s | 1,425 s |

One task check had to be repaired after the runs: for t17 (call build_index only when needed) my grep
wanted the call indented inside an `if`; both agents had written an equally correct helper
`if j.index >= 0 { return t.indexes[j.index] }` / `return table.build_index(...)`. The check now accepts
that, and both answers are counted as first-try passes (their files were not touched).

"Agent tokens" is the total the Agent tool reports for a subagent: its whole context over all its turns,
mostly the system prompt and the files it read, counted again on every turn. The difference per task
(indent − braces) has median −637 tokens, ranges from −8,479 to +12,354, and indentation was cheaper in 13
of 20 tasks. That spread comes from the agent's choices (how many files it reads, how many turns it
takes, whether it adds a test), not from the syntax: the same task varies by more than the 4.5% that the
syntax saves on the files.

<!-- chart: indent-agent-tokens unit=" tok" title="Agent tokens per task" caption="Claude Opus 5.5 subagents, 1 run each, 18 December 2026" -->
![Agent tokens per task](../../bench/charts/indent-agent-tokens.svg)

| task | braces | indentation |
|---|---:|---:|
| t01 OFFSET | 125414 | 127025 |
| t02 BETWEEN | 🟢 **117880** | 🔴 122133 |
| t03 ENDS | 🔴 124536 | 🟢 **120339** |
| t04 "1 row" | 87077 | 85871 |
| t05 LIMIT bug | 81655 | 80635 |
| t06 MAX bug | 🟢 **81686** | 🔴 86815 |
| t07 lexer bug | 🟢 **74531** | 🔴 86885 |
| t08 dollars bug | 73706 | 73419 |
| t09 join bug | 🟢 **76170** | 🔴 80788 |
| t10 merge helpers | 73974 | 73406 |
| t11 extract fn | 76579 | 75664 |
| t12 rename field | 🟢 **84457** | 🔴 88902 |
| t13 AVG rounding | 82060 | 81355 |
| t14 doubled quotes | 91549 | 89982 |
| t15 diff explain | 🟢 **73754** | 🔴 83532 |
| t16 diff report | 63070 | 62665 |
| t17 move | 80970 | 79564 |
| t18 test plan | 🔴 108329 | 🟢 **99850** |
| t19 test exec | 87716 | 86008 |
| t20 table hint | 105267 | 102369 |

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

Per task results with all fields: eval/results.json; the answers: eval/runs/TASK/VARIANT-1/out/.

**No second run.** The plan allowed a second run of 10 tasks per variant if the load average was below 20.
It was 19–20 (20.4 at the decision), and with 40 of 40 runs passing at first try a second run could not
show an accuracy difference anyway; it would only have added samples of the noisy token totals.

## Conclusion

- **Braces cost little.** Dropping block braces saves 3.7% of the tokens of a typical file (median; 2.7–5.3%
  for half the files), 4.5% on the 2,900-line minidb, 3.5% on all Fledge code. It removes 17% of the
  lines, but a `}` line is only 1–2 tokens. Two spaces instead of four save nothing. Tabs save another
  3–4%, and with braces too, so tabs are a separate, equally large lever.
- **Agents handled both equally well, in this sample.** All 40 runs compiled and passed every check at
  the first try, including the tasks that should be hard for indentation (moving a line one level out of
  a loop, an `else if` chain inside a loop, applying a diff that adds an `else if`). No agent wrote a stray
  `}` in the indent variant, although it had never seen it before this session.
- **The saving did not show up in what the agents spent.** Answers were 5% smaller where both variants
  wrote the same files, but whole-run tokens were within ±1% (indent +1.0% in sum, −637 in the median of
  per-task differences): the variation between runs is larger than the effect.
- **Uncertainty.** 20 tasks, one run each, one model. 20/20 vs 20/20 means the tasks were too easy to
  separate the variants: they cannot exclude a failure rate a few percent higher for either variant, and
  with 20 runs a difference below roughly 15 percentage points would not be visible at all. Agents could
  not compile, so the results say nothing about fix loops. Errors in the indent variant (a wrong indent)
  may be silent logic errors rather than compile errors, which this sample did not provoke. Claude's own
  tokenizer was not measured.

Verdict: switching Fledge to indentation would buy about 4% fewer tokens in the code, no measurable change
in agent accuracy or agent cost on this sample, and costs a second syntax for agents that know C-like
languages. It is not worth a language change on this evidence; if tokens matter, tabs are an equally large
lever that needs no change to the language.

## Files

- convert.py: braces ↔ indentation (`to-indent [--colon] [--indent 4|2|tab]`, `to-braces`, `roundtrip`)
- verify.sh: round trip and `fledge check`/`test` on all files
- tokens.py, tokens.cjs: token counts; tokens.json (all files, all variants), tokens.md (per file)
- corpus/: minidb, read-only copy from origin/claude/build-speed bench/big/fdg
- eval/: tasks.py (20 tasks, hidden tests), run.py (prepare/check), record.py (agent usage),
  summary.py, spec_braces.md, spec_indent.md, golden.txt, results.json, runs/ (answers and results)

Reproduce: `npm install --no-save gpt-tokenizer` (or set NODE_PATH), `bash experiments/indent/verify.sh`,
`python3 experiments/indent/tokens.py`, `python3 experiments/indent/eval/summary.py`.
