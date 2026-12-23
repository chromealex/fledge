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
