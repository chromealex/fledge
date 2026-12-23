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
- Written again on 2026-12-21 for all four languages, with the same instructions, after the short forms
  (`c ? a : b`, `fn f(x) = value`, spec/short.md) came into SPEC.md. The first run (18 Dec) had pass@1 154, 153,
  154, 154 and tokens 13,073 (Fledge), 7,070 (Python), 11,384 (Rust), 10,420 (TypeScript).
- `evaluate.py`: prompt + completion (cut at the stop words) + tests, run once: `fledge run`; `python3`; `rustc -O`;
  `deno check` (strict) then `bun`. Tokens: of the completions, o200k_base.

## Results

<!-- higher is better -->
| | Fledge | Python | Rust | TypeScript |
|---|---:|---:|---:|---:|
| pass@1, of 154 | 154 | 153 | 154 | 154 |

<!-- chart: public-multipl-e-tokens unit=" tokens" title="MultiPL-E HumanEval: tokens of the 154 completions" caption="o200k_base; the same model writes every language; 2026-12-21" -->
![MultiPL-E HumanEval: tokens of the 154 completions](../../charts/public-multipl-e-tokens.svg)

| | Fledge | Python | Rust | TypeScript |
|---|---:|---:|---:|---:|
| tokens of all completions | 10751 | 🟢 **7036** | 🔴 11648 | 10944 |

- pass@1 is at the ceiling for every language with this model: the one Python failure
  (`double_the_difference`) skips floats that are whole numbers. HumanEval no longer separates the languages;
  what it shows is that a model that has read SPEC.md writes correct Fledge as often as Python, Rust and TypeScript.
- Tokens: Fledge completions are 8% shorter than Rust's, 2% shorter than TypeScript's (a tie within marks.py's
  3%) and 53% longer than Python's. Fledge is shorter than Rust in 102 of 154 problems, than TypeScript in 85, than
  Python in 32. The model used the ternary only twice: the gain since 18 Dec is shorter bodies overall, so part of
  it is the model's run and not the language. Python's lead is mostly library calls: `string_to_md5` alone is 703
  tokens of MD5 written by hand against `hashlib.md5` in 26 (`use crypto` cannot appear inside a function body),
  `do_algebra` 308 against 36 (`eval`).
