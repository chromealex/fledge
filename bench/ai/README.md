# AI benchmark (1.1, stage 19)

How much does it cost a model to get a correct program in Fledge, Rust, Go, Python, TypeScript, C++ and Zig?
The same tasks are given in every language; the runner counts tokens, solved at the first try, repairs, time,
names that do not exist and the price. No result exists yet: a run spends tokens or a subscription's limit, so it
waits for the owner's yes.

## Commands

```
python3 bench/ai/run.py check                    # every reference solution passes every test
python3 bench/ai/run.py prompt wordfreq zig      # the first prompt of one task, as the model sees it
python3 bench/ai/run.py run --model "python3 bench/ai/models/fake.py" --budget-tokens 100000 \
    --tasks wordfreq,calc --langs fdg,py --repeats 1 --out /tmp/ai-fake
python3 bench/ai/run.py table /tmp/ai-fake       # medians per language, solved per task
```

`run` options: `--tasks`, `--langs` (default all), `--repeats 5`, `--repairs 4`, `--seed 1` (the order of languages),
`--max-tokens 16000`, `--hint equal|spec|none`. A stopped run resumes from its `--out` folder. `check` needs the
seven toolchains: a release `fledge` (or `FLEDGE=`), rustc, go, python3.12, deno, clang++ (C++23), zig 0.17.

## Models

`--model` is a program: one JSON request on standard input,
`{"system", "messages", "session", "max_tokens", "task", "lang", "attempt"}`, one JSON answer on standard output,
`{"text", "input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens", "cost_usd", "model", "session"}`.

- `models/fake.py` answers with the reference solution (`FAKE_BREAK=1` breaks the first answer); for tests.
- `models/claude_cli.py` asks the `claude` command line, logged in to a subscription. Every answer comes from a
  clean session in an empty folder, with no tools, no MCP servers, no settings, no repository and no network
  tools; repairs continue the same session. It removes API keys and base URLs from the environment.

The runner reads no API keys. Programs under test build and run in an empty temporary folder without network
(`sandbox-exec` on macOS, `unshare -rn` on Linux) and with an environment without keys.

## Tasks

12 tasks, each described once, in words, for all languages: 8 new programs, 2 changes to an existing program
(`inventory`, `stats`), 2 bugs to find (`dates`, `runlength`). Eight are in `tasks/`; four (`ledger`, `roman`, `stats`,
`runlength`) are kept out of the repository in `heldout/` until a run ends, so that nobody tunes a compiler, a hint or a
prompt on them.

A task folder holds `task.md` (the text), `task.json` (`kind`, and for a change the visible cases that show the new
behaviour), `cases.py` (generates the cases), `visible/` and `hidden/` (`NN.in`, `NN.out`, optional `NN.args`),
`ref/main.*` (a reference in each language) and for a change or a bug `start/main.*`. `python3 bench/ai/gen.py TASK`
writes the cases from the Python reference; `check` then proves the other six agree.

Rules that keep it fair:

- Only the standard library of each language, and no task that needs a module only some of them have.
- The starting code of changes and bugs has the same behaviour in every language.
- The visible examples go into the prompt; a solution passes when every hidden case gives the expected output
  (trailing spaces at line ends and trailing newlines do not count) and exits with 0.

## Prompt and hints

The system prompt asks for the whole program in one fenced block. With `--hint equal` (the default) every language
gets a reference of about the same size: Fledge its `SPEC.md` (18 KB), the others `hints/LANG.md` (14–16 KB),
written in the same order (program skeleton, numbers, strings, collections, sorting, errors, pitfalls, output,
compiler messages) and with no recipe for any task. `--hint spec` gives only Fledge its spec; `--hint none` gives nothing.

## One run

1. The first prompt: the language and its version, the task, the starting code, the visible examples.
2. The runner builds the answer and runs the hidden tests.
3. On failure the model gets the compiler's output or the first failing case, cut to 4,000 characters; at most 4 repairs.

Recorded per attempt (`runs.jsonl`, the whole dialogue in `transcripts/`): tokens in, out and cached, price, model time,
build time, test time, passed cases, names the compiler did not know (from each compiler's own "unknown name"
messages), and cases that passed before a repair and fail after it. `--budget-tokens` is required, and the runner stops
before a call that could pass it.

## Cost

12 tasks x 7 languages x 5 repeats = 420 runs per model, about 4–8 M tokens (most of it the hints, read again on each
repair). At API prices for Opus that is about $25 without extended thinking and $60–130 with it. On a subscription it
costs part of the limit instead; how much is measured by a trial of 3 tasks x 7 languages x 1 repeat (21 runs, about 5%
of the full run) before a full run is asked for.

## Without the API: Claude Code subagents

When the `claude` command line is not logged in, a run can be answered by subagents of a Claude Code session on the
owner's subscription. The runner asks `models/mailbox.py`, which writes each message to `$AI_MAILBOX/pending/`; the
session starts one fresh subagent per run and tells it to read that one file and use no other tool; the subagent's
answer and its exact token counts are taken from its transcript by `models/subagent_answer.py`; the runner is run
again and replays the answers it has. A repair continues the same subagent with the feedback file.

How it differs from `claude -p` and from the API:

- The subagent has Claude Code's own system prompt (about 47,000 tokens with its tool list) before ours, and has
  tools. The prompt forbids them, and the transcript shows which were used: in trial 1 every subagent made exactly one
  `Read` (its task file) and its hand-back, nothing else. It could have read the repository; that it did not is
  checked, not enforced.
- No temperature, no output limit, no choice of model beyond the session's; the model is the same for every language.
- Most tokens are that fixed overhead, the same for every language: compare languages by output tokens, repairs and
  solved, not by total tokens.
- The comparison between languages stays fair (same model, same overhead, same hint size, the same tests), but the
  numbers are not the numbers of a bare API call, and cannot be compared with other published benchmarks.

## Trial 1, 23 December 2026

3 open tasks (wordfreq, calc, dates) x 7 languages x 1, Claude Code subagents (Opus 5.5), hints of equal size.
Results in `results/trial-1/` (`table.md`, `runs.jsonl`, the dialogues and the token counts).

- 21 of 21 solved at the first answer; no repair, no unknown name, in every language. These three tasks are too easy to
  tell languages apart; the harder ones (wrap, toposort, ledger, roman, runlength, stats) have to do that.
- Output tokens per language, the three tasks together: Fledge 3,613, Rust 5,516, Go 4,498, Python 3,812,
  TypeScript 2,793, C++ 4,717, Zig 5,224.
- All tokens: 2.95 M, of them 2.24 M cache reads and 0.68 M cache writes; 30,200 output. At Opus 5.5 API prices
  ($4 / $20 per million, cache writes 2x, cache reads 0.05x) about $6.5, $0.31 a run, most of it the fixed
  overhead of a subagent.
- Full run (420 runs, with repairs on the harder tasks): about 65–80 M tokens counted this way, about $140–170 of
  API-equivalent use.
- Corrected on 23 December: the first count added a model call's usage once for each block of its answer (thinking,
  text, tool call), which made every number above about 1.5 times too large. `models/subagent_answer.py` now counts
  each call once. How much of a subscription's limit that is cannot be read from one trial while other work
  shares the limit; a full run should be done in parts, reading the limit before and after each.

## Trial 2, 23 December 2026

The six harder tasks (wrap, toposort, ledger, roman, runlength, stats) in all
seven languages, the same way as trial 1: 42 runs, one subagent each. Four of
the tasks are held out, so their answers and transcripts are kept outside the
repository; only the totals are here.

| | Fledge | Rust | Go | Python | TypeScript | C++ | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|
| solved at the end | 6/6 | 6/6 | 6/6 | 6/6 | 6/6 | 6/6 | 6/6 |
| solved at the first answer | 5/6 | 6/6 | 6/6 | 6/6 | 6/6 | 6/6 | 6/6 |
| output tokens, all runs | 18,460 | 12,825 | 13,138 | 8,743 | 11,860 | 16,737 | 18,886 |
| names that do not exist | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

The one miss: a Fledge answer failed one hidden test; one repair fixed it.
All tokens, cache reads included: 7.60 M (out 101 K, cache write 1.46 M,
cache read 6.04 M), about $15 at API prices (counted once per model call, see
the correction under trial 1). The Claude Code system prompt of each subagent
is most of it.

Both trials together: 63 runs, one repair, no hallucinated names. The tasks
are still too easy to separate the languages by success; output tokens are
the only signal so far (Python lowest, Fledge and Zig highest). Where those
tokens go is in `results/analysis-1.md`.
