# Three Julia Microbenchmarks tasks

The task definitions and sizes come from the [Julia Microbenchmarks project page](https://julialang.github.io/Microbenchmarks/dev/).
The [upstream repository](https://github.com/JuliaLang/Microbenchmarks) contains the original suite.
All seven programs here are independent implementations. No upstream code or timings are included.

## Work per process

| Task | Input per round | Compiled rounds | Interpreted rounds |
|---|---|---:|---:|
| `iteration_pi_sum` | 10,000 reciprocal squares | 20,000 | 500 |
| `recursion_quicksort` | 5,000 pseudorandom doubles | 1,000 | 50 |
| `recursion_fibonacci` | Fibonacci(20) | 20,000 | 500 |

Each program takes the task, input size and round count as arguments. Each table uses the same arguments
for all its languages. The two tables use different batch sizes to limit process startup costs without
making the interpreter tests too long. Compare times within one row of one table.

- **Sum.** Add `1/(k*k)` in binary64 from 1 through 10,000 in order. The upstream project page
  specifies 500 passes. The compiled run batches 40 such groups. To keep the inner loop dependent
  on the preceding result, the exclusive bound is the input plus the integer part of the last sum,
  initially one. This part stays one. All sums contribute to the output. The reference uses
  Python's `math.fsum` times the number of rounds, with a relative tolerance of 2 parts per trillion.
- **Sort.** Fill one array repeatedly from a Park–Miller sequence with seed 17, multiplier 48,271 and
  modulus 2,147,483,647. Divide by 2³¹ to get the same exactly representable doubles in all programs.
  Pick the middle item, partition with two inward scans and recurse on both remaining ranges.
  Recover the integers and sum each times its one-based sorted rank, reducing the running total
  modulo 2,147,483,647 after each round. The reference uses Python's built-in sort on the integers.
  Filling the array and calculating the checksum are timed. The checksum covers every item in every round.
- **Fibonacci.** Use two recursive calls above the base cases 0 and 1. The input to each round is
  20 plus the previous result modulo five, initially zero. Since Fibonacci(20) is 6,765, every call
  gets 20. The feedback prevents treating repeated calls as one constant. The reference computes
  Fibonacci iteratively and multiplies by the round count.

Local choices include the deterministic random stream, partition rule, feedback between rounds,
output checks and batch sizes. The suite here measures whole processes and reports milliseconds
instead of the upstream C-normalized scores. These measurements do not measure Julia itself.

## Run

Use a native 64-bit macOS or Linux environment with Fledge, clang, rustc, Go, CPython,
Ruby 4 and PHP CLI. No additional language packages are needed. From the repository root run

```sh
unset ANTHROPIC_BASE_URL OPENAI_BASE_URL
export PYTHON_JIT=0 FLEDGE_BIN="$PWD/target/release/fledge"
~/Projects/fledge-wt/job python3 -B bench/public/julia/bench.py prepare
~/Projects/fledge-wt/job --bench python3 -B bench/public/julia/bench.py measure --repeats 3
```

The two `job` prefixes are the coordinator on the project's Mac. On a dedicated machine run the
same Python commands directly. With `FLEDGE_BIN` unset the scripts use `target/julia/fledge`.

The first command builds Fledge with `--release --native`, clang with `-O3` and native CPU tuning,
Rust with `-O -C target-cpu=native`, and Go with `go build`. It checks two rounds per task in all
eight modes. The second table runs `fledge run --interpret`, CPython, Ruby with YJIT and ZJIT
disabled, and PHP with CLI OPcache and JIT disabled. Measurements stop if a verified program or
input source has changed.

Each cell gets a full warm-up followed by at least three new processes. The launcher in
[common.py](../common.py) times from fork through exit with the repository's [steady clock](../../clock.h).
Compilation is outside the measurements. Startup, argument parsing, input generation and output
are included. The order rotates after each round of measurements. Every output is checked,
including warm-ups. A failure stops the run.

`target/julia/report.md` holds the two median tables, tool versions, processor and load averages.
`target/julia/samples.json` holds all process times, expected answers and load before and after each row.
Treat runs on a shared machine as preliminary. Keep those numbers out of version control.
