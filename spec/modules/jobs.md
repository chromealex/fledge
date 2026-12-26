# jobs: work later or regularly

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Runs a function of yours later, or again and again, on one scheduler thread of its own, while the program does
other things (for example `http.serve`). Tasks run one after the other, each with its own memory; how threads work:
spec/concurrency.md.

| Call | Result |
|---|---|
| `jobs.every(seconds, task)` | a `Job`; `fn task()` runs every `seconds`, the first time after `seconds` |
| `jobs.after(seconds, task)` | a `Job`; task runs once, after `seconds` |
| `jobs.cancel(job)` | it does not run again; false if it had already ended |
| `jobs.wait()` | blocks until no job is left: for ever while an `every` job exists |
| `jobs.count()` | jobs waiting or running |

- `seconds` is an f64: `jobs.every(0.5, tick)`. An `every` job keeps its times: a run that was missed because
  another task took long is skipped, not made up. Time while the system sleeps does not count, except on Windows.
- `every` runs at most 1000 times a second; `seconds` of 0 or less stops the program there (FDG1008). With 0
  or less, `after` runs its task at once.
- A task takes nothing and returns nothing. It runs with a copy of what it captured, made when the job is added. What
  it finds goes into an `atomic` or a `mutex`, to files or a database; a task that changes captured arrays, maps or
  structs, or a global variable, is FDG0012.
- A runtime error in a task is written to stderr as JSON with `"job"`; an `every` job runs again next time.
  A bad memory access (FDG1033, from C code) ends the whole program, as nothing in memory is sure after it: run
  programs with jobs under something that restarts them (systemd, launchd, a container).
- The program ends when `main` returns, also with jobs waiting. End `main` with `jobs.wait()` or `http.serve`.

```
use jobs

fn tick() {
	print("tick")
}

fn bye() {
	print("done")
	exit(0)        // ends the whole program, with its jobs
}

fn main() {
	jobs.every(0.1, tick)
	jobs.after(0.35, bye)
	jobs.wait()
}
```

Prints `tick` three times, then `done`. `let j = jobs.every(...)` keeps the Job for `jobs.cancel(j)`.
