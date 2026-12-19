# MultiPL-E (HumanEval): pass@1 and tokens

[MultiPL-E](https://github.com/nuprl/MultiPL-E) translates the 161 HumanEval problems (a Python function's
signature, docstring and tests) into other languages, to measure how well models write code in each. Here it gets a
Fledge translator, and the same model writes all four languages.

## Source

- https://github.com/nuprl/MultiPL-E, commit `c9c7ed06b74d58811aa5f6b4de439588767a1366` (2026-12-08), sparse
  checkout of `dataset_builder` and `datasets/originals-with-cleaned-doctests` in `upstream/` (not in git).
- Licence: BSD 3-Clause with a machine-learning restriction (`LICENSE`): the contents may not be used as training
  data. Here they are only used to evaluate; the prompts in `prompts/` and the completions stay in this directory.

## How

- `humaneval_to_fdg.py`: the Fledge translator, written to MultiPL-E's translator interface (as
  `humaneval_to_rs.py` and the others). int is `long`, tuples of one type become arrays (as in its Lua and
  TypeScript translators), other tuples, `Union` and `Any` are skipped (as in its Rust translator); Fledge words used
  as parameter names get a `_`; tests compare text forms of both sides, since Fledge's `==` does not compare arrays
  and maps. It translates 155 of 161 problems (Rust 155, TypeScript 159, Python 161).
- `make_prompts.py` builds `prompts/<lang>.json` with MultiPL-E's own generic translator (its "transform" variation:
  doctests in the target language, terms verbatim) for Fledge, Python, Rust and TypeScript. Before use, every Fledge
  test program was checked with a stub body: all 155 compile, none passes.
- The problems: the 154 that all four translators translate (`sample.json`).
- Completions: local Claude subagents (the Agent tool, no API calls), one per language and batch (40, then 114
  problems), each with the same instructions: write only the function bodies, one attempt, no compiling or running.
  The Fledge agent was given SPEC.md and spec/ to read, as Fledge is new; the others got nothing.
- `evaluate.py`: prompt + completion (cut at the stop words) + tests, run once: `fledge run`; `python3`; `rustc -O`;
  `deno check` (strict) then `bun`. Tokens: of the completions, o200k_base.

## Results

<!-- higher is better -->
| | Fledge | Python | Rust | TypeScript |
|---|---:|---:|---:|---:|
| pass@1, of 154 | 154 | 153 | 154 | 154 |

<!-- chart: public-multipl-e-tokens unit=" tokens" title="MultiPL-E HumanEval: tokens of the 154 completions" caption="o200k_base; the same model writes every language; 2026-12-18" -->
![MultiPL-E HumanEval: tokens of the 154 completions](../../charts/public-multipl-e-tokens.svg)

| | Fledge | Python | Rust | TypeScript |
|---|---:|---:|---:|---:|
| tokens of all completions | 🔴 13073 | 🟢 **7070** | 11384 | 10420 |

- pass@1 is at the ceiling for every language with this model: the one Python failure
  (`double_the_difference`) skips floats that are whole numbers. HumanEval no longer separates the languages;
  what it shows is that a model that has read SPEC.md writes correct Fledge as often as Python, Rust and TypeScript.
- Tokens: Fledge completions are 15% longer than Rust's, 25% longer than TypeScript's and 85% longer than Python's
  (Fledge is shorter than Rust in 65 of 154 problems, than TypeScript in 41). Where Fledge loses most, the model
  wrote loops for what the others do with a library call: no sort by a computed key with ties in a second key
  (insertion sort written by hand in `sort_array`, 180 tokens vs Rust's 30), no split on several separators
  (`is_bored`, 190 vs 41), no integer power operator (`do_algebra`), no MD5 without a module (`string_to_md5`;
  `use crypto` cannot appear inside a function body). Recorded as final-tuning inputs in QUEUE.md.
