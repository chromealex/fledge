# Concurrency: parallel, spawn, channels

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

A preview in 1.0. The compiler refuses a program when it finds that two threads may change the same data, also under
two names. That check is tested, not proven, and it does not look into C code that you call ("What the check covers" below).

Works in every mode; tests in tests/ok/{parallel,tasks,channels,shared,shared_data,job_graphs}.fdg.
The language part (`parallel`, `spawn`, channels, locks) and the threads of modules (`http.serve`, `jobs`; last
section) rest on the same rule.

## The rule

Two threads never change the same data, and one thread never sees data that another changes.
The compiler checks these rules in Fledge code. Calls into C have limits described below.

- **Values that go to another thread are copied**: arguments of `spawn`, the result of `wait`, values sent on a
  channel, values put into or taken out of a lock. Slots and sums of `parallel` are not copied: parts write
  them in place. (Moving a value that nothing uses afterwards, instead of copying it, is left for later.)
- **Parallel code only reads what was there before it.** Inside `parallel` nothing may change a variable, array,
  map or struct from outside, except the slot of its own item (`out[i] = ...`), fields of its own item (below) and
  a sum (`total += ...`).
- **The only data shared on purpose** are channels, atomic counters and values in a `mutex`, and each has
  safe operations only; also frozen values, which nothing can change, and rings and atomic arrays (below).
- **Raw C pointers stay on their thread.** A value with a `ptr` in it cannot go to another thread in any of these ways,
  and a line of `parallel { }` cannot give one back (FDG0012), nor can a function value that captured it be called on
  another thread or leave the parallel code that made it: nothing knows whether the C library allows that, or who still uses the object. One task owns the object and
  the others send it requests through a channel; `fledge spec c` has the example. Databases are
  the exception ("Databases" below). An explicit `link "counter.c" threadsafe` allows an experimental
  `shared_ptr[Counter]` across tasks. The library must synchronize access, and the owner must join users before
  freeing the object. Ordinary `ptr` stays confined even in that binding. See `fledge spec c`.

### What the check covers

The compiler follows data through names, fields, items, calls, results and captured values: after `let w = [xs]`,
`w[0][0] += 1` in parallel code is a change of `xs` (FDG0011). What depends on values is looked at when the program runs:
the same struct twice among the items of a loop, or the same row twice, stops it (FDG1034), a loop that writes into an
array which another name may hold runs on one thread when it does, and jobs of a graph that reach the same data run one after the other.

It cannot look into two things: C code, and functions that C code calls from a thread of its own (an `extern fn` of the
program that gets a function value). There the program has to keep the rule itself. When it does not, two threads
change the same memory with no order between them, and nothing is promised about that program any more: values may be
wrong, and it may stop with FDG1033 or crash.

Where it cannot tell two things apart it takes them for one, so it refuses some programs that have no race:

| Refused | Write instead |
|---|---|
| a part changes what its item points to: `push(e.path, p)`, `e.seen[k] = v`, `e.team.score += 1` | a new value, stored in the item: `e.path = path_of(e)` |
| a part reads a field that the loop changes in another item: `e.x += e.target.x` | the old values, read before the loop: `let xs = map(es, e => e.x)` |
| a part changes its item and gives it to another thread, and a field of the item may point to another item: `send(c, e)`, `e.x += 1.0` | send the values that are needed, `send(c, e.x)`, or copies made before the loop |
| each part changes a range of one array: `fill(a, from, to)` | a slot per item or row, `rows[i] = filled(i)` |
| two lines of `parallel { }` change two arrays or fields: `scale(a)`, `scale(b)` | `let a = scaled(a0)`, `let b = scaled(b0)` |
| a struct holds shared data and data of the part of one type: `Work { seen: [], data: data }` | `data: copy(data)`, or pass `data` beside the struct |
| a part changes its own struct and links shared data into it afterwards (the order of lines isn't looked at): `x.sub.n = i`, `x.sub = old[0].sub` | `x.sub = Sub { n: old[0].sub.n }`, a new value |

### Databases

One Db may serve many threads; the modules see to it that no two use a connection at once.

- `sqlite.Db` goes to other threads in every way: captured by a handler, as an argument of `spawn`, through a channel, into
  parallel code. All use its one connection in turn.
- `postgres.Db` is a pool, and each call takes a free connection. A function value may capture it: a handler of `http`,
  a job, `let f: fn(int) -> int = k => count(db, k)` with `spawn f(1)`. As an argument of `spawn`, in a channel or in parallel code it is
  refused (FDG0011, FDG0012).
- A transaction belongs to the work that began it: a call of a handler, a task, a part of `parallel`, a job, or `main`. Other work
  with the same Db is not in it. One that is open when its work ends, also by an error, is rolled back.
- A Db that such work opens is closed when the work ends, unless `keep` was called for it. Calls on a closed Db fail with an error
  that says so, in every thread.

`fledge spec sqlite` and `fledge spec postgres` have the rest.

### Rows changed in place

A range loop can call a function on its own row of a matrix of numbers or booleans.

```fledge
fn fill(row: [int]) {
    for j in 0..len(row) {
        row[j] = j+42
    }
}

fn main() {
    let rows = map(range(0, 100), i => array(10, i))
    parallel for i in 0..len(rows) {
        fill(rows[i])
    }
    assert rows[99][9]==51
}
```

- The loop body is a single direct call. Pass the row as `rows[i]` with the loop index itself.
  Other arguments may be numbers or booleans passed by name or as literals.
- The function can read and write elements of that row, use `len` and do scalar arithmetic.
  It cannot resize the row, access other rows or call another user function.
- Before any part runs, the loop checks that no two indices in its range refer to the same
  row, even on one thread. For example, `array(100, [0])` has 100 independent rows. With
  `let r = [0]`, `map(range(0, 100), i => r)` repeats one row and gives FDG1034 when filling all
  100 rows. A repeated row outside the range is fine.

### Items changed in place

Each part may change its own item of an array of structs, also in a function that gets it:

```fledge
struct Team {
	speed: f64
}

struct Ent {
	x: f64
	v: f64
	team: Team
}

fn step(e: Ent, dt: f64) { e.x += e.v * dt * e.team.speed }

fn main() {
	let team = Team { speed: 2.0 }
	let es = map(range(0, 1000), i => Ent { x: f64(i), v: 1.0, team: team })
	parallel for e in es { step(e, 0.1) }
	parallel for i in 0..len(es) { step(es[i], 0.1) }
}
```

- A part may store anything in a field of its item: a number, a text, a new array or struct, or one that others have too.
  What it made stays after the loop. Only a C object stays on its thread (FDG0012).
- The contents of an array, map or struct that the item points to do not change: `push(e.path, 1)` is FDG0011, as two
  items may hold the same array, and the loop does not look for that. Make a new one and store it: `e.path = ...`.
- The loop changes **and reads** these fields only through the item itself: `e.x`, `es[i].x`, or a parameter that gets
  exactly `e`. `e.target.x` or `es[i + 1].x` may be the item of another part, so its value would depend on which part is
  first. Other fields of any struct may be read: `e.team.speed`, `e.target.name`. `print(t)`, `copy(t)` and `==` read
  all fields.
- No struct stands twice among the items. The loop looks at that before it starts, with any number of threads, and
  stops with FDG1034, which names both positions. It looks at all items of its range, also at those that the body
  skips. Nothing to write for it; a million items made in order take about 0.3 ms, in any other order 1 to 2 ms.

For a million small items whose loop does little, a `value struct` is faster: its items lie in the array itself.

So `parallel` gives the same results as the same code without it.
Global variables belong to the main thread, but for a `let` that the program only reads, such as a lookup table
(spec/globals.md), and inline functions copy what they capture (spec/functions.md), which is what makes this cheap to check. `parallel`, `spawn` and `lock` are contextual words; the new built-ins (`wait`, `send`, `receive`, `close`, ...) can be
replaced by functions of yours, as other built-ins can.

## parallel for: the same work on many items

```
fn main() {
    let xs = range(0, 1_000_000)
    let out = array(len(xs), 0.0)
    var total: long = 0
    parallel for i in 0..len(xs) {
        let v = sqrt(f64(xs[i]))
        out[i] = v*2.0            // own slot: allowed
        total += long(xs[i]%7)    // sum: allowed
    }
    print(total)
}
```

- `parallel for i in a..b` and `parallel for x in items`. Items are spread over all cores; small loops stay
  on one thread. Release builds already run long loops of `map`, `filter`, `sum` and the like this way.
- The body may read every visible name. It may change only its own `let`/`var` names and what it makes itself.
- `out[i] = v`: `i` must be the loop variable of a range, and `out` an array made in this function (by
  `array`, `[]`, a literal, `map` or `copy`) that was not given to anything before the loop: no `let b = out`,
  no call `f(out)`, not stored in a field. Reading it is fine: `for x in out`, `len(out)`, `sum(out)`. In the
  body only `out[i]` may touch it. After the loop it is a normal array.
- `total += e`: `total` is a `var` from outside of type `long` or `u64`. Parts are added at the end. For an
  `int` or `f64` total, write slots and `sum` them after the loop.
- Calls can change values made in the body. For values from outside, see the rules above for
  changing rows and struct items in place.
- What a part makes and stores through the loop's own item (`e.name = "unit "+str(i)`), also in a nested loop, stays
  until the region that the loop is in ends (spec/memory.md), also after another value has replaced it. So a loop of
  frames that does this grows, with 200 new texts a frame by 10 to 25 KB a frame. Memory stays flat when the parts
  write slots and a plain loop stores them: `parallel for i in 0..n { names[i] = ... }`, then `for i in 0..n {
  es[i].name = names[i] }`, with `names` made in each frame. That is for compiled code (`run`, `build`, `build
  --release`): with `--interpret` such loops grow too, also a plain loop that stores new texts in older items, by 6 to
  18 KB a frame. Numbers, and value structs in compiled code, take nothing.
- No `break` or `return`; `continue` ends one item.
- A runtime error in an item stops the loop; the error of the first failing item (in order) is reported,
  the same as without `parallel`. `print` writes whole lines; their order may differ from run to run.

## parallel { }: a few things at once

```
struct Tree {
    kids: [Tree]
}

fn build(depth: int) -> Tree {
    if depth==0 {
        return Tree { kids: [] }
    }
    parallel {
        let left = build(depth-1)
        let right = build(depth-1)
    }
    return Tree { kids: [left, right] }
}
```

- Each line is `let name = expr` or a call, and they run at the same time. The names are visible after the block.
- A line may not use a name made by another line of the block. Writing rules as for `parallel for`.
- Nesting is fine: idle cores take waiting lines (work stealing). Deep recursion like the tree above only
  splits while cores are free, so it is not slower than the plain version on one core.
- The error of the first failing line (in order) is reported.

## spawn and wait: work that runs on its own

```
fn fetch(url: str) -> str! {
    ...
}

fn main() {
    let a = spawn fetch("https://a.example")   // a: task[str!]
    let b = spawn fetch("https://b.example")
    print(wait(a)?)                            // waits for the result
    print(wait(b)?)
}
```

- `spawn f(x, y)` starts a call of a function (by name, or a variable of a fn type) on a thread of its own and gives a `task[T]`, where T is
  the result type of f; `task` for a function that returns nothing. The arguments are computed first, here.
- `wait(t)` waits for the end and gives the result. Waiting again gives the same value.
  Many tasks: `let rs = map(ts, t => wait(t))`.
- A task may wait for a channel, a lock or another task, so every task has its own thread. Use `spawn` for
  tens to thousands of jobs that wait or run long, and `parallel` for splitting work over cores.
- A runtime error in a task ends only the task; `wait` reports it in the waiting thread, with the line of the
  `spawn`. A `T!` result is a normal value of `wait`: `wait(t)?`.
- When `main` or a test ends, it waits for its tasks that are still running; errors of tasks nobody waited for
  are reported then. `exit(code)` in a task ends the program.
- `spawn f(x)` alone as a statement is fine for a function that returns nothing; otherwise keep the task.

### Cooperative cancellation

`cancel(t)` asks a task to stop. It returns true for the first request before the task
publishes its result. Later requests return false. A request can race with a normal
return. Use `wait(t)` to observe completion and get the task's actual result.

```fledge
fn process_items(items: [int]) -> int {
    var count = 0
    for x in items {
        if cancelled() { break }
        if x>0 { count += 1 }
    }
    return count
}

fn main() {
    let t = spawn process_items([1, 2, 3])
    cancel(t)
    print(wait(t))
}
```

- `cancelled()` stays true after a request. It is false outside a task. Parallel
  parts and graph jobs see the request of the task that started them. A new
  `spawn` has its own request.
- Check before work and at intervals in long loops. Finish cleanup and return
  normally. The task releases its working memory on exit as usual. The result
  stays available to repeated calls of `wait`.
- A request ends the waits of the task, the one under way and those that begin later. The task goes on and gets a
  value:

  | Wait | After the request |
  |---|---|
  | `time.sleep` | returns; a later sleep takes at most 10 ms, so a loop that only sleeps does not take a whole core |
  | `receive(c)`, `for x in c` | `none`, also when c has values: they stay for others |
  | `send(c, x)` | sends when c has room; else returns, and x is not sent |
  | calls of `http` and `postgres` | the error `cancelled` |
  | `wait(t)`, `lock` | wait as before, as there is no value to give |
  | files, `process`, `sqlite`, C code, a host name that `http` looks up | not interrupted |

- `none` from `receive` means that c is closed and empty, or that the task is cancelled: `cancelled()` tells which.
- Nothing is closed by a request. Streams and pools that the task opened are closed when it ends, those given to `keep`
  stay. An open stream can be read on by another task. A database connection whose answer was not read is not used
  again, and the server rolls back its transaction; a `commit` that was under way may have happened.
- Cleanup that has to wait runs in a task of its own: `wait(spawn clean_up())`.
- A time limit: `jobs.after(5.0, () => cancel(t))`. `jobs.cancel` is something else: it removes future calls of a timer.

## Channels

```
fn produce(c: chan[int], n: int) {
    for i in 0..n {
        send(c, i)
    }
    close(c)
}

fn main() {
    let c: chan[int] = channel(100)   // up to 100 values wait in it
    spawn produce(c, 1000)
    var total: long = 0
    for x in c {                      // until c is closed and empty
        total += x
    }
    print(total)
}
```

| Call | Result |
|---|---|
| `channel(n)` | new `chan[T]` holding up to n values (n ≥ 1); needs a known type, as `[]` does |
| `send(c, x)` | puts a copy of x in; waits while c is full |
| `receive(c)` | the next value as `T?`; waits while c is empty; `none` once c is closed and empty |
| `close(c)` | no more sends; receivers get what is left, then `none` |
| `for x in c` | receives until `none` |

- Many tasks may send to and receive from one channel; each value goes to one receiver, in the order sent by
  each sender.
- A channel, task, mutex or atomic is passed as itself, not copied: give the same channel to many tasks.

## Shared state: atomic and mutex

```
struct Stats {
    hits: long
    pages: [str]
}

fn visit(m: mutex[Stats], hits: atomic, page: str) {
    atomic_add(hits, 1)
    lock m as s {          // s is the value in m, only inside the block
        s.hits += 1
        push(s.pages, page)
    }
}
```

| Call | Result |
|---|---|
| `atomic(x)` | new counter of type `atomic`, a long |
| `atomic_add(a, x)` | adds x and gives the new value |
| `atomic_get(a)`, `atomic_set(a, x)` | read, write |
| `atomic_cas(a, old, new)` | sets new if the value is old; true if it did |
| `mutex(x)` | new `mutex[T]` holding a copy of x |
| `lock m as s { ... }` | waits until no other thread holds m, runs the block with s as the value |

- Inside `lock`, `s` can be changed and assigned, like a `var`. Values that go from outside into s, or from s
  to outside (assignment, `push`, `return`, `send`), are copied, so nothing in m is seen without the lock.
- `return`, `break`, `continue` and runtime errors leave the block and give m free.
- Locking m again inside its own block, or two tasks taking two mutexes in opposite order, is a deadlock
  (FDG1020 below). Parallel code inside `lock m` that locks m waits forever for now: the thread that holds m
  waits for the parts, and is not counted as waiting.

## Order: what one thread sees of another

"A before B" means: everything the thread did up to A (data, files, C memory behind a `ptr`) is seen by the thread
that does B, and by what it starts later. The same in every mode (tests/ok/memory_model.fdg):

- Everything before `spawn f(x)` is before the first line of f. The end of the task, also by an error, is before the
  return of each `wait(t)` for it, and before the end of `main`.
- Everything before `parallel` is before each of its parts, and the end of each part that ran is before the line after it. The
  parts have no order among themselves.
- `send(c, x)` is before the `receive` that takes x, and `close(c)` before a `receive` that gives `none`. Values
  leave a channel in the order in which they went in.
- The end of a `lock m` block is before the start of the next one for the same m. Which waiting thread is next is open.
- Operations on `atomic` and `atomics` are sequentially consistent: all threads see one order of all of them, in which
  those of each thread keep their order. An atomic operation is before each one that reads what it wrote, so data written before
  `atomic_set(ready, 1)` is there for a thread whose `atomic_get(ready)` gives 1. There are no weaker orders to choose.
  `atomic_add` and `atomic_cas` are one step each.
- A push into a ring is before the pop that takes the value. A job of a graph is before the jobs that wait for it, and the
  end of every job before the return of `run(g)`.
- What comes before `jobs.after(...)` or `http.start(...)` is before the function that they run.

Two threads that use the same memory, at least one of them to change it, need such an order between them. In Fledge code the rule
at the top of this page sees to that; for memory of C behind a `shared_ptr`, the locks of the library do.

Anything else has no order: `sleep`, the clock and `print` give none. Prints of two tasks may come in any order, each line
whole; `len(r)` of a ring is the value of some moment and may have changed when it is used.

## Sharing without copies: freeze

Experimental in 1.0 (`fledge spec stability`).

```text
let table = freeze(load_table())   // a deep copy in read-only memory, once
let t1 = spawn lookup(table, "a")  // no copy: the task reads the same memory
send(c, table)                     // no copy either
```

- `freeze(x)` gives a deep copy of x that no thread can change. Copies of a frozen value for other threads
  (`spawn`, `send`, `mutex`, `wait`) give the value itself, so big read-only data (tables, meshes, maps of
  settings) is shared for free. `parallel` code and jobs read it as any other value.
- A change of a frozen value (`xs[i] = v`, `push`, `t.name = ...`, a map store) stops the program with FDG1029,
  also inside a function that got it as an argument. Change a copy: `let c = copy(t.rows)`.
- Frozen values live until the program ends: freeze big data once, not small values in a loop. Each one takes
  whole pages (16 KB on Apple chips). A frozen value may hold channels, mutexes and atomics (they are shared),
  but no function values or `ptr` (FDG0012).

## Moves into channels

`send(c, x)` copies x. When x is an array made in the same block (by `array`, `[]`, `map`, `copy`, ...) that
was only indexed, measured or pushed to before the send and is not used after it, nothing can see x any more,
and the data of an array of numbers or value structs goes to the receiver without a copy. The receiver of an
array of more than 4 KB of plain items never copies it a second time. So a producer that fills a new buffer
each round and sends it costs no copies:

```text
for k in 0..rounds {
	let buf = array(4096, 0.0)
	fill(buf, k)        // a call that takes buf: copied at the send
	send(c, buf)
}
```

Here `fill(buf, k)` gives buf to a function, so it is copied; `for i in 0..n { buf[i] = ... }` in place of the
call keeps the move.

## Atomic arrays

| Call | Result |
|---|---|
| `atomics(n)` | n atomic longs, all 0, of type `atomics`; passed as itself like an atomic |
| `atomic_add(a, i, x)`, `atomic_get(a, i)`, `atomic_set(a, i, x)`, `atomic_cas(a, i, old, new)` | as for `atomic`, on item i |
| `len(a)` | n |

`parallel` code may use them (counters, histograms, bins of a sort, visited flags). An index out of range is
FDG1001.

## Rings: the real-time path

Experimental in 1.0 (`fledge spec stability`).

A `ring[T]` is a queue of a fixed size for plain values (numbers, bool, enums without values, structs of these).
Its operations never allocate, lock, wait or call the system, so one end of it may be an audio callback, a render
thread or a C callback, and any number of threads may push and pop (a bounded queue of D. Vyukov, lock-free).

| Call | Result |
|---|---|
| `ring(n)` | new `ring[T]` holding up to n values; needs a known type: `let r: ring[f32] = ring(4096)` |
| `ring_write(r, xs)` | puts items of xs in, in order, until r is full; gives how many |
| `ring_read(r, out)` | takes items into out from its start, until out is full or r empty; gives how many |
| `ring_push(r, x)` | puts x in; false when r is full |
| `ring_pop(r)` | the next value as `T?`, `none` when r is empty |
| `len(r)` | values waiting |

`ring_write` and `ring_read` with arrays made beforehand are the real-time path: no allocation in compiled code.
`ring_push` and `ring_pop` make a small value (the argument array and the `T?`), so use them outside of the
real-time thread. A full or empty ring does not wait: the caller decides (drop, retry, play silence). C code of a
module reads and writes a ring with `tn_ring_take(r, to, n)` and `tn_ring_give(r, from, n)`, which have the same
guarantees.

## Job graphs

Experimental in 1.0 (`fledge spec stability`).

A graph holds jobs, functions that run on the threads of the pool every time the graph runs. It is built once
and run every frame, as the systems of an ECS:

```
fn integrate(pos: [Vec3], vel: [Vec3], dt: [f32]) {
	parallel for i in 0..len(pos) {     // the job splits its own work too
		pos[i] = pos[i] + vel[i] * dt[0]
	}
}

fn main() {
	let pos = array(n, Vec3 { x: 0.0, y: 0.0, z: 0.0 })
	...
	let g = graph()
	job(g, () => gravity(vel, dt))     // changes vel
	job(g, () => integrate(pos, vel, dt))  // reads vel: runs after gravity
	job(g, () => age(ages))            // shares nothing: runs at the same time as both
	let draw = job(g, () => collect(pos, out))
	job(g, () => present(out), [draw]) // after: waits for these jobs as well
	for frame in 0..frames {
		dt[0] = step_time()
		run(g)                         // returns when every job has ended
	}
}
```

| Call | Result |
|---|---|
| `graph()` | a new, empty `graph` |
| `job(g, f)`, `job(g, f, after)` | adds `f`, an inline function `() => call` or a function name; gives its number (0, 1, ...). `after`: numbers of jobs added before it that it waits for |
| `run(g)` | runs every job once and returns when all have ended |

- **The order is that of adding, where it matters.** The compiler knows which captured values a job may change
  (also under another name, `let w = [pos]`, and in functions it calls); before each run the runtime lists the arrays, maps and structs that each job can reach.
  Two jobs that reach the same one, one of them changing it, run in the order they were added; others run at
  the same time. So `run(g)` gives the results of running the jobs one after the other in the order added,
  whatever the number of threads. `after` adds an order where no data is shared (output, files).
- Arrays of numbers or value structs count as one thing (their items are not looked at), frozen values and texts
  not at all, so a graph of systems over component arrays costs little to order; the order is kept from run to
  run while the data the jobs reach stays the same.
- Jobs may use `parallel`, `spawn`, channels and locks. Idle threads take ready jobs and parts of the `parallel`
  loops of running jobs (one pool for both).
- A runtime error in a job skips the jobs that wait for it; the others finish; `run` then reports the error of
  the first failing job (in the order added). A job that waits for another job through a channel may wait
  forever: order such jobs with `after`.
- A job may read a `let` global that nothing changes, but use no other global variables, also not through the
  functions it calls (FDG0012): they belong to the main thread. Give it the data in an array or struct that it captures.
- A job captures its values when it is added, like any inline function: arrays, maps and structs are shared,
  numbers are copied. Give a job values that change between runs in an array (`dt[0]`) or an atomic.
- `job` and `run` are not allowed in `parallel` code, and a graph cannot go to another thread (FDG0012). Graphs
  live until the program ends.
- Memory: a job that only writes numbers or value structs into the arrays it gets frees what it made when it
  ends. A job that pushes to outside arrays or stores texts or arrays into outside data keeps its memory as long
  as the function that called `run`, as a call of a function value does.

## Errors

| Code | Meaning |
|---|---|
| FDG0011 | `parallel` code changes data another thread may read: an outside variable, an item or field of outside data, a call that changes an outside argument, `out[k]` with k not the loop variable, a slot array that is not fresh, or `+=` on an int or f64 total. Fix: write a slot, use a `long` total, or `copy` the data first |
| FDG0012 | misuse of `spawn`, `parallel`, channels or locks: `spawn` without a call, `break`/`return` in `parallel for`, a line of `parallel { }` that is not `let` or a call or uses another line's name, a `ptr` sent to another thread, `==` or `print` of a task, channel, mutex or atomic, `job`/`run` in parallel code, a job graph or a function value given to another thread, a `ring` of values that are not plain |
| FDG1019 | `send` on a closed channel, or `close` of a closed one |
| FDG1020 | deadlock: every task waits (for a channel, a task or a lock) and none can go on. Lists what each waits for |
| FDG1021 | the system gives no more threads for `spawn` |
| FDG1029 | a frozen value was changed (`freeze`); change a copy |
| FDG1030 | a job graph used wrongly: `after` names a job that is not added before it, or `job`/`run` while the graph runs |

Habits from other languages are FDG0003, with a fix where one is clear:

| Written | Fledge |
|---|---|
| `go f(x)`, `thread::spawn(\|\| f(x))`, `std::thread::spawn`, `tokio::spawn(f(x))`, `new Thread(...)` | `spawn f(x)` |
| `async fn f`, `await t`, `t.await`, `t.join()`, `t.join().unwrap()`, `Promise.all(ts)` | `fn f`, `wait(t)`, `map(ts, t => wait(t))` |
| `make(chan int, 10)`, `mpsc::channel()`, `sync_channel(10)` | `let c: chan[int] = channel(10)` |
| `c <- x`, `<-c`, `tx.send(x)`, `rx.recv()` | `send(c, x)`, `receive(c)` |
| `chan int`, `Sender<int>`, `JoinHandle<int>`, `Promise<int>` (types) | `chan[int]`, `task[int]` |
| `Mutex::new(x)`, `sync.Mutex`, `m.lock()`, `m.Lock()` | `mutex(x)`, `lock m as s { ... }` |
| `AtomicI64::new(0)`, `fetch_add`, `atomic.AddInt64` | `atomic(0)`, `atomic_add(a, 1)` |
| `.par_iter()`, `#pragma omp parallel for`, `sync.WaitGroup` | `parallel for`, `wait` on each task |
| `select {` | no select: one channel per receiver, or one channel of an enum |

## Limits of the design

- No `select`, no timeouts on `receive`. A task that computes and never asks `cancelled()` runs to its end. No grain size for `parallel for` (it makes
  up to 8 parts per thread). A channel of an enum serves several kinds of
  message; a task ends when it returns.
- `extern fn` (C code) is outside the check: C code that keeps pointers across threads has to keep the rule itself.
- `parallel` inside an `http` handler or a job runs on the pool too; the handler thread helps while it waits.

## How it is built (for compiler and runtime work)

`parallel`, `spawn` and `lock` are contextual words (only at the start of a statement, or `spawn` before a
call), so programs that use them as names keep working.

**Checker** (src/check/conc.rs). Types `task[T]`, `chan[T]`, `mutex[T]` and `atomic` are `Ty::Handle(kind, T)`.
The built-ins are one `B::Conc` whose first argument is the operation (`ast::op`). Statements `SK::Conc`:
`Conc::For`, `Conc::Block` (lines), `Conc::Lock`. After all functions have types, `races` checks the rule:
- Effects: which parameters each function changes (assigns an item or field, `push`, `pop`, `sort`, `sort_by`,
  `reverse`, `remove`, `insert`, or passes on to a parameter that changes), a fixed point over all functions.
  A name made from a place (`let y = p.items`, `for x in p.items`) counts as that place.
- src/check/shared.rs looks at the data behind the names (FDG0011 and FDG0012 for changes under another name). It
  begins at the code for other threads, follows what that calls, and goes up to callers only from functions that hand
  data of their caller over; so a program without threads pays next to nothing. Units of one call level are looked
  at on all cores. The check has its price: for a program of 19,200 functions with 1,600 parallel
  loops, `fledge check` takes about 2% more instructions than the compiler before it, and about 16% more when these
  loops reach nearly every function.
- In a parallel body every name from outside is read-only, deeply (FDG0011 at the first write, with the name and its
  line). Allowed: `out[i] = v` for the loop variable of a range when `out` is fresh (made in this function by
  `array`, `[]`, `map`, `copy`, ... and before the loop only indexed, measured or pushed to; a function value made
  before the loop that uses `out` makes it not fresh, `let f: fn(int) -> int = i => out[i]`, but for one given
  directly to `map`, `filter`, `any`, `all`, `count` or `find`; when a loop around this one does not make `out`,
  what stands after it counts too), and `total += e` for an outside `long` or `u64` (all sums of a loop have one
  type). In the body, slot arrays and sums are not read otherwise, but for `out[i]` itself. `break`, `return` and
  `?` are FDG0012.
- EXPERIMENTAL: `out[i] = v` also into an array that is not fresh (a parameter, a capture of a
  job) when its items are plain (numbers, bool, value structs of these) and the body reads no other data that
  could hold `out` (an array of arrays, a struct, a map, a function value). Other names of out's type may be
  `out` itself: before the loop src/conc.rs compares them (op SAME), and the loop runs on one thread when two
  are the same array. This is what systems of an ECS do: `pos[i] = pos[i] + vel[i] * dt`.
- A function value whose type is that of an inline function that changes what it captures or gets (or of a
  named function that changes a parameter) may not be called in parallel code, nor a function that calls such
  a value (FDG0011); a job that calls one counts as changing everything it holds.
- A `ptr` or a function value (its closure shares the captured values) does not cross threads: FDG0012 for
  arguments and results of `spawn`, `send` and `mutex`.
- Habits of other languages are found on the tokens before parsing (src/conc/habits.rs); their lines give
  no other syntax errors.

**Lowering** (src/conc.rs, after `lift`, so the backends see only functions, closures and calls of
`tn_conc(op, a, b, c, d)`). A `parallel for` body becomes a function `(closure, lo, hi, acc)` that runs items
lo..hi-1 and stores its sums in `acc`; outside names are captured in the closure, as `lift` does for inline
functions. Each line of `parallel { }` becomes a closure that writes its value into a one-item slot array.
`spawn f(x)` becomes a closure holding f's arguments and a function that pushes the result into an array.
`lock` becomes LOCK (a copy out), the body, and UNLOCK (a copy back) before every way out. `for x in c` is a
loop around RECV_ARR. `main` and tests end with JOIN_ALL when the program spawns. Then every handle is a `Ptr`.
Values cross threads by descriptors (`r`, `a`, `m`, `e`, `s`, `n`, `h`, see tn_cp_val in src/runtime.c)
made from their types at compile time, after values::decide (spec/values.md): a value struct or enum holds no
pointers, so it is `n Z`, its bytes, in place in arrays, structs and slots (in a box of its own when larger
than the 16 bytes of a slot of a channel or mutex). The interpreter keeps every struct on the heap and gets a
second descriptor ("compiled#interpreter"). Only the `T?` that RECV makes stays on the heap in compiled code.

**Runtime** (src/runtime.c, the end; Linux, macOS and Windows, where SRW locks, condition variables and
CreateThread stand in for pthreads):
- *Pool*: one worker per performance core but one (FLEDGE_THREADS) and one queue of groups under a spin lock;
  idle workers and waiting owners spin a while before they sleep, so most forks wake no thread. A `parallel for`
  is cut into at most 8 parts per thread, which threads claim with an atomic counter; the caller works on its
  own group and on others while it waits, so nesting needs no extra threads. A nested loop runs inline when no
  worker is idle. `parallel { }` forks its lines only to idle workers and only in the top log2(threads)+3
  levels of nesting; below that its lines run one after the other, and from level 16 on as plain code (op
  DEEP: the same on every machine, so errors read the same), which costs nothing in deep recursion. The first
  failing part (in order) is the error reported.
- *Tasks*: a thread each, from a cache of idle threads (1 s), with the stack size of main (the interpreter:
  256 MB) and its own alternate signal stack. The arguments are copied into the task's arena; the result is copied out at `wait`, and the task's
  memory is freed then. Errors are re-raised in the waiting thread with the line of `spawn`.
- *Channels*: a ring of n slots, one mutex (first-fit on macOS), waiters that spin a little before they sleep. *Mutex*: a value and a pthread mutex.
  *Atomics*: a long with `__atomic` builtins.
- *Deadlock*: an atomic count of threads that can go on (main, tasks, and module threads, which never count as
  waiting). Blocking in `wait`, `receive`, `send`, `lock` and JOIN_ALL lowers it; the thread that wakes
  another raises it for that one first. The thread that takes it to 0 writes the list of what each waits for
  and wakes `main`, which raises FDG1020. Locking a mutex the thread already holds is FDG1020 at once.
- *Errors*: every part and task runs under `tn_run_guarded`; error state is per thread; `print` writes whole
  lines under a lock once a second thread exists (`tn_mt`).
- *Interpreter*: `tn_set_conc_hook` lets the runtime call closures of src/interp.rs on any thread, each with a
  machine of its own; bytecode frames of src/vm.c are per thread.

**Memory** (with spec/memory.md). Every thread has its own bump arena, so making values needs no lock.
- A part that keeps nothing (`keeps` is 0 when no slot or line value holds memory) frees what it made with
  mark/release. A part that keeps values runs in a loan arena: the arena is attached
  to the owner thread's arena (`TN_LOAN`), so its chunks live as long as the owner's region that made the
  slot array, and own.rs regions of the owner free them together. Loan arenas grow in chunks of 1 MB, which
  are kept for the next parallel code. src/fast.rs counts what a part stores into its slots as stored by the
  function that made the slot array, so a loop around parallel code still frees each round.
- Function values for other threads are copied with what they captured, because the function that made them may return
  first. Only a closure itself knows what it holds, so in a program that gives one away each closure carries a
  descriptor of its values behind the address of its code (`describe` in src/conc.rs, `tn_cp_fn` in src/runtime.c).
  Data that a function reaches in two ways is copied once. `spawn` copies into the memory of the task; servers and
  timers get memory that their last user frees (`tn_hand`, `tn_fn_keep`, `tn_fn_drop`). A `sqlite.Db` or
  `postgres.Db` stays one for all; calls after it is closed fail.
- Values that cross threads are deep copies, strings too (the arena that made one may be freed first);
  handles are shared. A copy is the price of the rule: values have no reference counts.
- Handles (tasks, channels, mutexes, atomics, rings) are the exception: each counts its owners, with atomic steps. An
  owner is a region of memory that has the handle (a `TN_HANDLE` record, given back when the region ends), a message, a
  value in a mutex, a result, or the task itself while it runs. Passing a handle on inside one thread costs nothing; a
  copy for another thread counts one up (letter `k` of the descriptors). The last owner frees the handle with
  what it still holds, such as messages nobody received. A task that failed and that nobody waited for is kept until the
  program can report its error. A job graph lives until the program ends.
- A handle that holds itself, directly or through others (a channel sent into itself, a task given a channel in which its
  own handle waits), is never freed. Take the message out, or give the parts a channel from outside.

**Tests**: tests/ok/{parallel,tasks,channels,shared}.fdg in every mode, tests/threads.sh (1, 2, 8 and 128 threads,
tests/threads/check and runtime, `--tsan` for ThreadSanitizer on the C of `--release --emit-c`).
**Benchmarks**: bench/threads/.

## Threads of modules

Servers and jobs follow the rule above without any new syntax.

A function that a module calls gets its own fresh values (a request, a socket), works on them, and returns.
It may not use global variables but for a `let` that nothing changes, and captured values are copies, so it reaches nothing
that another thread can change: its arguments, constants, and what it makes itself. Threads therefore share no Fledge
data, and need no locks. State that lives longer (users, counters, sessions)
goes into a `mutex` or channel given to the server, or into a file or database (`sqlite`, `postgres`).

```
use http

fn handle(r: http.Request) -> http.Response {
	if r.path=="/" {
		return http.text(200, "hello")
	}
	return http.text(404, "no page "+r.path)
}

fn main() {
	http.serve(8080, handle)?    // runs until the program ends
}
```

The handler is a function value (spec/functions.md) of type `fn(http.Request) -> http.Response`: a function
by name, as `handle` above, or an inline one, `r => http.text(200, greeting)`. The server gets a copy of the function
with all that it captured, once, when it starts; all its threads read that copy, until the server stops. So a handler
cannot change what it captured, and later changes of that data are not seen: both are FDG0012. What the threads share
and change lies in a `mutex`, an `atomic` or a database. Frozen values and handles are not copied. Timers of `jobs`,
`websocket` handlers and `spawn f()` of a function value `f` work the same way.
Function values given to C code of the program, to `objc` blocks or to the `vk` debug callback are not copied: C may
call them on the same thread, where changing captured data is right. They need the `ffi` permission, and the program
must keep them and what they captured alive, and not let C call them from another thread while that data is in use.

### Threads of the HTTP server

- `http.serve(port, handler)` starts one thread per core (performance cores on Apple chips; `FLEDGE_HTTP_THREADS`
  sets the number). Each thread has its own event loop (kqueue on macOS, epoll on Linux, WSAPoll on Windows),
  takes new connections from the shared listening socket, reads requests and calls the handler itself. No request
  moves between threads, so there is no queue and no lock on the way of a request.
- HTTP/1.1 with keep-alive and pipelining, `Content-Length` and chunked request bodies, `Expect: 100-continue`.
  Limits: 64 KB of headers (431), 64 MB of body (413), 10 s for the headers, 30 s for the body, 60 s idle on a kept connection (then closed).
- Each request runs in a coroutine: a small stack of its own on the thread of its connection. A handler that waits
  in `http.get`, `http.send`, `http.read`, `mail.send` or `time.sleep` leaves the thread to other requests and goes on
  there later, so one thread has thousands of them open. Nothing changes in the handler. It keeps the thread, and holds up
  the other connections there, while it computes, waits for a lock, a channel, a task or a file, looks up a
  host name, uses libcurl, or waits inside `lock`, `parallel` or a function called by C. For servers that do much
  of that raise `FLEDGE_HTTP_THREADS`.
- A request that waits takes some 80 KB on macOS. A thread runs at most 10000 requests at once; more wait until one ends.
- `http.start(port, handler)` does the same but returns at once, with the port (0 takes a free one);
  `http.stop(server)` takes no more requests, lets those that run end, and returns. Tests use this with local servers.
- `websocket.serve` gives each connection a thread of its own for its whole life, so that a handler can wait in
  `websocket.receive`. It suits up to some thousands of open sockets.

### Memory of a request

Every thread has its own bump allocator (src/runtime.c), so allocation needs no lock, and a coroutine that waits has one of its own.
Before a call of the handler the place in this memory is noted (`tn_mark`); after the answer is written it goes back
there (`tn_release`). All memory of a request is freed in one step, with no garbage collector and no pause. The same
holds for each run of a job.

The header maps of the request and of the answer keep their index outside the bump memory; the server frees
them after each answer (`tn_module_map_free`). Arrays, maps and texts above 4 KB come from malloc but are
listed in the request's memory and freed with it (spec/memory.md).

### Errors in handlers and jobs

- A runtime error in a handler (index out of range, failed assert, int overflow, endless recursion) ends only
  that call. The server answers 500, writes the error as JSON to stderr with the request line, and goes on.
  The same for a job: the error is written, and an `every` job runs again at its next time.
- A bad memory access (FDG1033, from C code) ends the whole program at once, with exit code 101: other answers could be
  wrong after it. Run servers and programs with jobs under something that restarts them (systemd, launchd, a container).
- `exit(code)` in a handler ends the whole program.
- Calls over the network can fail and return `T!` (spec/errors.md): `let r = http.get(url)?`.
- `parallel` inside a handler or a job uses the shared pool; the handler thread works on its own loop while it waits.

### jobs

`jobs.every(seconds, task)` and `jobs.after(seconds, task)` run `fn task()` on one scheduler thread, one task
after the other, each with its own memory. A slow task delays the next ones; a run of `every` that was missed
is skipped, not made up. `jobs.wait()` blocks until no job is left. The program ends when `main` returns, also
with jobs waiting, so a program of only jobs ends with `jobs.wait()`; one with a server keeps running in
`http.serve`.

### How a module does it (std/*.c)

C code of a module uses these functions of the runtime (end of src/runtime.c):

| Function | Use |
|---|---|
| `tn_thread_new()`, `tn_thread_lost()` | before a thread starts: it counts as one that can go on, so `main` may wait for what its handlers send; `lost` takes that back when the thread does not start |
| `tn_thread_init()`, `tn_thread_end()` | first and last on each thread that runs Fledge code: the signal stack, so endless recursion is FDG1009; `end` frees it and the memory of the thread |
| `tn_guarded(f, arg)` | runs `f(arg)`; a runtime error inside returns its JSON instead of ending the program |
| `tn_mark()`, `tn_release(m)` | memory of one call |
| `tn_fn_keep(f)`, `tn_fn_drop(f)` | one more, one less user of a function value (`HANDS` in src/conc.rs names the C functions that get a copy) |
| `tn_module_text`, `tn_module_struct`, `tn_module_map`, `tn_module_map_set`, `tn_module_map_entry`, `tn_module_map_free` | make, read and free Fledge values |

Fields of a struct are placed as `Layout::new` in src/ast.rs says: fields of 8 bytes in the order written,
then the smaller ones. Modules keep their structs simple so that the C side can rely on it, and test it.

### Choices

- **Own server, not a library.** Embeddable C servers are GPL (mongoose), large (civetweb, MIT, about 20000 lines),
  LGPL (libmicrohttpd) or big frameworks (h2o). A small HTTP/1.1 server (std/http.c) with an
  event loop per thread is enough for Fledge, has no dependency, and is tested by tests/net/ok/http_test.fdg and
  tests/net.sh (malformed requests, pipelining, slow clients). TLS comes from a vetted library (`http.serve_tls`;
  `fledge spec http`), or from a proxy in front such as Caddy or nginx.
- **Client of its own, libcurl for the rest.** HTTP/1.1 and https (OpenSSL) are in std/http.c, so that a request can wait
  without its thread. Proxies, other schemes and https on Windows go through libcurl, opened when the first request
  needs it. Mail has an SMTP client of its own.
- **Thread per core, handler in a coroutine on the I/O thread.** A pool of handler threads behind I/O threads
  would cost a hand-over per request; a switch to a coroutine and back takes some 50 ns. A coroutine stays on its
  thread, so data of a thread needs no lock. There is no `async` in the language: which calls wait is known to
  the runtime (`tn_wait_fd`), not to the types.
