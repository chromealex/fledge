# Notes on clocks

## CLOCK_MONOTONIC of macOS goes back

Seen on 19 December 2026, Apple M3 Ultra, macOS 15.6. A program read one clock without a pause and printed every
step back; one such program ran for each of three clocks at the same time.

- 20:07:30.849: `CLOCK_MONOTONIC` went back by 89.182 ms. At 20:07:30.850 the system log shows `timed` calling
  `settimeofday` after it had asked a time server; it gives the correction as 89.187 ms.
- That was its only step back in 75 billion reads until 20:45. `CLOCK_MONOTONIC_RAW` and `CLOCK_UPTIME_RAW` took none in
  96 billion reads each.
- 15 runs of 100 million reads on one thread and 6 runs on 8 threads, per clock, had found nothing before. What counts
  is the moment, not the number of reads.
- The log has 12 such corrections between 11:24 and 20:08 that day, of 51 to 123 ms, in both directions.

The first sign was the C program here: 9,999,999 of 10,000,000 reads were in order.

So `tn_monotonic` (src/runtime.c), which everything in the runtime and the standard modules uses, reads
`CLOCK_UPTIME_RAW` there. It stands still while the system sleeps, as `CLOCK_MONOTONIC` does on Linux;
`CLOCK_MONOTONIC_RAW` goes on (man clock_gettime; not tried with a sleeping Mac).

## The benchmarks

The C programs that measure use `STEADY` of bench/clock.h since that day. Before, a run that a correction fell into
could be up to about 0.1 s too short or too long. This concerns only what was timed in C: bench/run.py (the ten
programs and the scripting table), the public suites (bench/public), bench/zero and bench/embed. The other tables are
timed in Python, whose `perf_counter` is `mach_absolute_time` on macOS (`time.get_clock_info`), the clock behind
`CLOCK_UPTIME_RAW`.
