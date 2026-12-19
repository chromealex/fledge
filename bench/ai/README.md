# AI benchmark: design (planned for 1.x)

Nothing here runs yet, and no result exists. The benchmark asks how much it costs a coding agent to get a correct
program in Fledge, Rust, Go, Python, TypeScript, C++ and Zig. Running it spends tokens, so it waits for the owner's yes.

## Tasks

12 tasks, each described once, in words, for all languages: 8 new programs, 2 changes to an existing program, 2 bugs to find.
A program reads standard input and arguments and writes standard output, so the hidden tests (input and expected
output) are the same files for every language. Rules that keep it fair:

- Only the standard library of each language, and no task that needs a module only some of them have.
- The starting code of changes and bugs is written in each language's own style and passes the same visible tests.
- A reference solution in every language passes the hidden tests before a task counts.
- Nobody tunes a compiler, a spec page or a prompt on these tasks; one third of them stays unpublished until a run ends.
- Models know little Fledge, so it gets its spec in the prompt. Those tokens count. A second table gives every
  language a reference of the same size.

## One run

1. Prompt: the task, the language and its version, the visible example.
2. The model answers with the files. The runner builds them and runs the hidden tests in an empty folder, without network.
3. On failure the model gets the compiler's output or the first failing case, cut to 4,000 characters; at most 4 repairs.

Same model, settings and limits for all; 5 repeats; languages in random order. Measured: tokens in and out, passed at first try,
number of repairs, time (model, build), names that do not exist (from each compiler's "unknown name" errors), tests that
passed before a repair and fail after it, solved at the end. Reported as medians with the spread of the repeats;
failures stay in the tables. Tokens only, no prices.

## Runner

- Refuses to start without `--budget-tokens N`, and stops before a call that could pass it.
- Talks to a model through a program of the user's choice (JSON in, JSON out). It ships only with a fake model for tests, and
  reads no API keys; programs under test get an environment without them.
- Keeps every prompt and answer, so that tables can be made again without new calls.

## How many tokens

Estimate, not measured: 12 tasks x 7 languages x 5 repeats = 420 runs per model. Assumed: prompt 600 tokens, answer 1,000,
feedback 300, 0.6 repairs per run; the Fledge spec is about 5,000.

| | runs | tokens per run | total |
|---|---:|---:|---:|
| six languages | 360 | 3,300 | 1.2 M |
| Fledge, with its spec | 60 | 11,700 | 0.7 M |
| **direct mode** | 420 | | **1.9 M** |
| the same when hidden reasoning makes answers 10x longer | 420 | | 7.9 M |
| agent mode (a tool loop), at the 67,000 per run measured for the Zero comparison in README.md | 420 | 67,000 | 28 M |

Proposal: direct mode with one model first, with a budget of 8 M tokens; a trial of 2 tasks (about 0.3 M) before it.
