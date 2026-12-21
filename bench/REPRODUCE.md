# Reproducing the benchmark tables

`bench/reproduce.sh` measures the tables of bench/README.md and bench/*/README.md again on your machine, with the same
harnesses, and redraws their marks and charts. It never changes the committed tables unless you pass `--write`.

```
cargo build --release
bench/reproduce.sh --quick                 # 1 run of two small tables (modules random and time): checks the setup
bench/reproduce.sh --only core             # bench/README.md: run time, memory, size, build time
bench/reproduce.sh --only modules:json+csv # some module tables; --only modules is all of them
bench/reproduce.sh                         # everything (hours); --write puts the results into the repository
```

On a shared machine put each group into the bench queue on its own: `job --bench bench/reproduce.sh --only core`.

## What it does

1. **Tool versions.** It prints the versions it finds next to those the committed tables used: rustc 1.99.1 and
   Apple clang 17.0.0 for compiled tables; Python 3.15.2, Node.js 22.23, Bun 1.4.5, PHP 8.6.1, Ruby 4.0.10,
   Lua 5.5.1 and LuaJIT 2.1 for interpreter tables. A different or missing compiler stops it (exit 3) unless you
   pass `--allow-mismatch`; a different interpreter is a warning, as it changes only its own column. Python is
   `python3.15` if there is one, else `python3`; `PYTHON=...` picks another.
   On an ARM64 Mac every tool must be an ARM64 program: a harness stops when it finds an Intel one, often an old `ruby`.
   Then put the right one first: `PATH=/opt/homebrew/opt/ruby/bin:$PATH`.
2. **Machine.** CPU, cores (performance and efficiency), RAM, OS, power source, load average at the start, the
   Fledge version and commit go to the top of `SUMMARY.md`. A load above 16 is a warning: the committed tables
   were measured at the load their captions give (about 10 to 30; other agents were running).
3. **Harnesses**, in a copy of bench/ under `--out` (default `target/reproduce/DATE-TIME/tree`), so nothing they
   write lands in the repository. Repetitions are those of the committed tables unless `--runs N`:

   | group | command | repetitions | tables |
   |---|---|---|---|
   | core | `bench/run.py 5 --min` | best of 5, build times median of 5 | bench/README.md: run time, memory, size, build time; on macOS also CPU energy |
   | scripting | `bench/run.py 5 --scripting` | median of 5 | bench/README.md: run from source |
   | modules | `bench/modules/run.py NAME 5 --min`, one module at a time | best of 5 | bench/modules/README.md |
   | threads | `bench/run.py --threads 5` | median of 5 | bench/threads/README.md |
   | flagship | `bench/flagship/bench.py 5`, then `tables.py` | best of 5 | bench/flagship/README.md, bench/README.md |
   | shaders | `bench/shaders/bench.py 5` (macOS) | 5 | bench/shaders/README.md |
   | parallel | `bench/parallel/bench.py build / measure W --runs 3 / tables`, if present | 3 per thread count | bench/parallel/README.md |
   | generics, f32 | `bench/generics/run.py 5`, `bench/f32/run.py --runs 5` | 5 | their READMEs |
   | real-shaders | `bench/shaders/real/bench.py 3`, then `readme.py` (macOS) | best of 3 | bench/shaders/real/README.md |
   | embed | `bench/embed/run.py 5` | best of 5 | bench/embed/README.md |
   | jobs | `bench/jobs/bench.py 5 --min` | best of 5 | bench/jobs/README.md |
   | values | `bench/points/bench.py`, `bench/ecs/bench.py`, `5 --min` | best of 5 | bench/modules/README.md (points), `tables/ecs.md` |
   | interfaces | `bench/interfaces/run.py 5` | median of 5 | `tables/interfaces.md` |
   | scale | `bench/scale/run.py --fledge --others --runs 3` | best of 3 | `tables/scale.md`, for bench/scale/README.md |
   | untuned | `bench/untuned/bench.py GROUP 5 --min`, one group at a time (`untuned:json+csv`) | best of 5 | `tables/untuned-*.md`, for bench/untuned/README.md; sets of files that were not fetched are named there |
   | public | `bench/public/SUITE/bench.py measure 5`, then `tables` (`public:clbg+awfy`) | best of 5 | bench/public/*/README.md |
   | objc | `bench/objc/run.py --runs 5` (macOS) | median of 5 | bench/objc/README.md |
   | variance | `bench/reproduce.py variance` | 3 sessions of 10 | below |

   The columns of C#, Java, Kotlin, Go, Swift and Zig (bench/langs.py) come with core, flagship and modules, for every
   tool that is installed. Tables without a chart name (scale, untuned) are put into their README by hand.

   Left out, also by `all`, and named in `SUMMARY.md`:

   | what | why |
   |---|---|
   | bench/ai | needs a paid model service; only a design so far, without results |
   | bench/public/multipl-e | new answers need a paid model service; the published ones are in the repository |
   | AIVERSE (experiments/aiverse) | the engine is not public |
   | bench/zero | needs the Zero compiler; with it: `python3 bench/zero/bench.py` |
   | bench/rattle | needs x86-64 Linux and a separate download; it has no run times |
   | bench/public/rosetta, bench/tokens.cjs | token counts, the same on every machine |

4. **Tables and charts.** Each harness's tables go to `tables/GROUP.md` (logs to `logs/`), with marks
   (bench/marks.py) and charts (bench/charts.py, into `charts/`). Then bench/reproduce.py puts the new numbers into
   copies of the READMEs (`readme/`, with `readme.diff`): a table gets the numbers of the generated table with the
   same chart name (bench/README.md's names of bench/run.py's tables are mapped: `run-time` is `run-time-m3`, fib is
   `fib(42)`, `fledge` is Fledge fast...). Cells it has no new number for keep the old one, such as the Zero
   column. The chart caption then names this machine and the date; the prose around a table is not changed, so
   correct its dates and loads by hand. Marks and charts are drawn again.
5. **`--write`** copies the changed READMEs, the new charts and the variance (below) into the repository.

## Checking repeated runs

For new runs of core, parallel and embed, the first launch of each built program is a check. It is excluded
from the sample. This avoids counting the system check of new binaries on macOS. A timed process still starts
from scratch. Each repetition must give the same answer. The scripting group starts each engine on hello first.
The minidb tables use the same launcher and median for the run time of the optimised program in every language.
These changes apply on the next measurement of each table. See the date on each page.

## Reading the marks

🟢 is the best value of a row and 🔴 the worst; lower is better except in tables marked `higher` (requests per
second, throughput). Values within the tolerance of each other tie and get the same mark: 3%, or more when
bench/run.py measured more noise than that between the quartiles of the runs of that row. A row whose values
are all within the tolerance has no marks. So a 🟢 that is 2% ahead of the next value is a tie, not a win.

## Energy

On macOS bench/run.py also prints the CPU energy of each program in joules. The kernel counts it for every process and
gives it for your own without administrator rights (`proc_pid_rusage`, `ri_energy_nj`). It is the share of the processor
cores that the process used: not the GPU, the screen or the power supply, so compare programs with each other, not with a meter.

## Variance

How much a row moves between runs on the machine of the committed tables, so you can tell a difference from
noise. `bench/reproduce.py variance` builds fib, matmul, words and trees in Fledge release, C (clang -O3) and
Rust, and runs them 10 times in each of 3 sessions, interleaved, under the bench queue (no other jobs). Quartile
spread: the middle half of all 30 runs, relative to their median; max-min: the whole range; between sessions:
the spread of the 3 session medians.

<!-- variance -->
3 sessions of 10 interleaved runs each, 2026-12-18, load 10.8 at the end. Seconds.

| row | median | min | max | quartile spread | max-min | between sessions |
|---|---:|---:|---:|---:|---:|---:|
| fib, Fledge release | 0.388 | 0.38 | 0.571 | 2.1% | 49.3% | 0.5% |
| fib, C | 0.695 | 0.691 | 0.87 | 0.5% | 25.8% | 0.4% |
| fib, Rust | 0.735 | 0.732 | 0.967 | 0.8% | 32.0% | 0.2% |
| matmul, Fledge release | 0.0775 | 0.0766 | 0.298 | 0.4% | 285.8% | 0.1% |
| matmul, C | 0.0766 | 0.0759 | 0.331 | 0.5% | 332.8% | 0.3% |
| matmul, Rust | 0.0777 | 0.0772 | 0.241 | 0.6% | 210.8% | 0.1% |
| words, Fledge release | 0.158 | 0.157 | 0.38 | 0.5% | 141.4% | 0.3% |
| words, C | 0.0839 | 0.0835 | 0.267 | 0.5% | 218.2% | 0.2% |
| words, Rust | 0.258 | 0.243 | 0.493 | 14.4% | 97.1% | 6.4% |
| trees, Fledge release | 0.0289 | 0.0283 | 0.239 | 1.2% | 729.6% | 0.4% |
| trees, C | 0.341 | 0.337 | 0.511 | 0.7% | 50.9% | 0.4% |
| trees, Rust | 0.186 | 0.18 | 0.352 | 1.1% | 92.5% | 0.7% |

Largest quartile or session spread: 14.4%; median over the rows: 0.6%.
<!-- /variance -->

How to read it:

- Medians repeat well: between sessions they moved by 0.7% or less in 11 of 12 rows. The 3% tolerance covers that.
- words in Rust is the exception: 14.4% between the quartiles, 6.4% between sessions. For such a row a difference of
  10% says nothing; bench/run.py widens the tolerance of a row by its own quartile spread for this reason.
- Single runs do not repeat: the slowest of 30 took 0.16 to 0.25 s longer than the median in every row (the cause was
  not looked into), 8 times the median for trees in Fledge. Never compare tables made with `--runs 1` or `--quick`.
- These are three sessions right after each other on one day. Other days, loads, processors, compilers and OS
  versions can move whole columns by more; then compare the ratios inside a row, not the seconds.
