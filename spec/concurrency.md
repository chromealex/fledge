# Concurrency: parallel, spawn, channels

**Status: design. Not built yet; the tests in tests/pending/ are written against it.**
This page joins two designs into one: the language part (`parallel`, `spawn`, channels, locks; branch
claude/threads) and the threads of modules (`http.serve`, `jobs`; branch claude/modules-net, last section).
Both rest on the same rule.

## The rule

Two threads never change the same data, and one thread never sees data that another changes.
The compiler makes sure of it; there is nothing to remember:

- **Values that go to another thread are copied**: arguments of `spawn`, the result of `wait`, values sent on a
  channel, values put into or taken out of a lock. When nothing uses a value afterwards, the compiler moves it
  instead, which costs nothing. Text is never copied: a `str` cannot change.
- **Parallel code only reads what was there before it.** Inside `parallel` nothing may change a variable, array,
  map or struct from outside, except the slot of its own item (`out[i] = ...`) and a sum (`total += ...`).
- **The only data shared on purpose** are channels, atomic counters and values in a `mutex`, and each has
  safe operations only.

So there are no data races, and `parallel` gives the same results as the same code without it.
There are no global variables and no closures in Fledge, which is what makes this cheap to check.
`parallel`, `spawn` and `lock` are keywords; the new built-ins (`wait`, `send`, `receive`, `close`, ...) can be
replaced by functions of yours, as other built-ins can.

## parallel for: the same work on many items

```
fn main() {
    let xs = range(0, 1_000_000)
    let out = array(len(xs), 0.0)
    var total: long = 0
    parallel for i in 0..len(xs) {
        let v = sqrt(float(xs[i]))
        out[i] = v * 2.0          // own slot: allowed
        total += long(xs[i] % 7)  // sum: allowed
    }
    print(total)
}
```

- `parallel for i in a..b` and `parallel for x in items`. Items are spread over all cores; small loops stay
  on one thread. Release builds already run long loops of `map`, `filter`, `sum` and the like this way.
- The body may read every visible name. It may change only its own `let`/`var` names and what it makes itself.
- `out[i] = v`: `i` must be the loop variable of a range, and `out` an array made in this function (by
  `array`, `[]`, a literal, `map` or `copy`) that was not given to anything before the loop: no `let b = out`,
  no call `f(out)`, not stored in a field. In the body only `out[i]` may touch it. After the loop it is a
  normal array.
- `total += e`: `total` is a `var` from outside of type `long` or `u64`. Parts are added at the end. For an
  `int` or `float` total, write slots and `sum` them after the loop.
- Calls are fine, also of your functions, as long as they do not change data from outside: a function that
  pushes to or assigns into a parameter may only get values made in the body.
- No `break` or `return`; `continue` ends one item.
- A runtime error in an item stops the loop; the error of the first failing item (in order) is reported,
  the same as without `parallel`. `print` writes whole lines; their order may differ from run to run.

## parallel { }: a few things at once

```
fn build(depth: int) -> Tree {
    if depth == 0 {
        return Tree { kids: [] }
    }
    parallel {
        let left = build(depth - 1)
        let right = build(depth - 1)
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

- `spawn f(x, y)` starts a call of a named function on a thread of its own and gives a `task[T]`, where T is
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
  (FDG1020 below).

## Errors

| Code | Meaning |
|---|---|
| FDG0011 | `parallel` code changes data another thread may read: an outside variable, an item or field of outside data, a call that changes an outside argument, `out[k]` with k not the loop variable, a slot array that is not fresh, or `+=` on an int or float total. Fix: write a slot, use a `long` total, or `copy` the data first |
| FDG0012 | misuse of `spawn`, `parallel`, channels or locks: `spawn` without a call, `break`/`return` in `parallel for`, a line of `parallel { }` that is not `let` or a call or uses another line's name, a `ptr` sent to another thread, `==` or `print` of a task, channel, mutex or atomic |
| FDG1019 | `send` on a closed channel, or `close` of a closed one |
| FDG1020 | deadlock: every task waits (for a channel, a task or a lock) and none can go on. Lists what each waits for |
| FDG1021 | the system gives no more threads for `spawn` |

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

- No `select`, no timeouts on `receive`, no cancelling of a task. A channel of an enum serves several kinds of
  message; a task ends when it returns.
- `extern fn` (C code) is outside the rule: C code that keeps pointers across threads is its own business.
- `parallel` inside an `http` handler or a job runs on the pool too; the handler thread helps while it waits.

## How it is built (for compiler and runtime work)

This part depends on claude/memory (reference counts), which is not merged yet. Revise it when it lands.

**Checker** (src/check.rs). New statements `ParFor`, `ParBlock`, `Lock`; expression `Spawn`; types `Task(T)`,
`Chan(T)`, `Mutex(T)`, `Atomic`; built-ins `wait channel send receive close atomic atomic_* mutex`.
- Effect per function, found once for all functions (a fixed point over the call graph, as the `Info` of
  src/fast.rs does today): which parameters it may change (assign an item or field, `push`, `pop`, `sort`,
  `reverse`, `remove`, `m[k] =`, or pass to a parameter that changes). A name made from a parameter (`let y =
  p.items`) counts as the parameter.
- In a parallel body every outside name is read-only, deeply. FDG0011 at the first write, with the name, the
  line where it was made, and a fix. A slot array is checked by a scan of the function from its `let` to the
  loop: only `a[k]`, `a[k] = v`, `len(a)` and `push(a, v)` allowed.
- Crossing types: everything except `ptr` (FDG0012). Handles (`task chan mutex atomic`) cross as themselves.

**Code** (src/clif.rs, src/cgen.rs and the interpreter src/interp.rs). A parallel body and each line of a
`parallel { }` become an outlined function `fn(ctx *, lo, hi, acc *)`; outside names go into a ctx struct,
as `tn_par` loops of src/fast.rs do today in C. `spawn f(a, b)` becomes a wrapper `fn(args *) -> result`
plus `tn_spawn(wrapper, args, size)`; the arguments are handed over first (below). Built-ins are runtime
calls. `for x in c` is `while let`-style around `tn_chan_receive`.

**Runtime** (src/runtime.c, `#ifdef` for Linux and macOS):
- *Pool for `parallel`*: one worker per performance core (FLEDGE_THREADS as today), each with a Chase-Lev
  deque; idle workers steal. It replaces the single global job of `tn_pool`, which cannot nest or run two
  loops at once. A loop is split in halves on demand (lazy binary splitting, as rayon does): a half is pushed
  only while some worker is idle or the own deque is short, so deep recursion costs a counter check, not a
  push. A thread that is not a worker (main, a task, an http handler) puts its job into a shared inbox and
  works on it itself while it waits. The timing of first items in `tn_par` stays the cut-off for small loops.
- *Tasks*: one OS thread per task, from a cache of idle threads (a finished thread waits 1 s for new work).
  Stack as for main. A task block holds state, result, error JSON, mutex and condition. ~2 µs from the cache,
  ~15 µs for a new thread.
- *Channels*: ring buffer of n slots, one mutex, two conditions. Lock-free only if the benchmarks ask for it.
- *Deadlock*: a global count of tasks that can run. Blocking in `wait`, `receive`, `send` or `lock`
  decrements it; the thread that wakes another increments it for that one before the signal. When a thread
  takes it to 0, it reports FDG1020 with the wait list. Pool workers and module threads (http) never count as
  waiting.
- *Errors*: `tn_guarded` (from modules-net) around each task and each part; output of print under a lock per line.
  `tn_err`, `tn_jmp` and `tn_catching` become thread-local: today the runtime keeps one error for the whole
  process, and the interpreter (src/interp.rs) says it is not for two threads at once. The interpreter runs
  parallel bodies and tasks on threads of its own with the same pool and handing over.

**Memory.** Every thread keeps its own bump allocator (`__thread tn_cur`), so making values needs no lock.
- *Handing over* (`tn_hand(v, type)`): copies a value deeply, except `str` and handles. With reference counts,
  a node whose count is 1 is moved, not copied: the compiler gives up its own reference on the last use (so a
  value still used later has count 2 and is copied). The walk changes no count of other threads' data.
- *Counts*: plain (not atomic) by default. A thread-local flag `tn_mt` is set while a thread runs parallel code
  (a worker in a part, a waiting thread that helps); then counts change with atomic operations, because a
  parallel body reads outside data that other parts read too. A `str` that crossed threads is marked shared
  (count < 0 means atomic) for the rest of its life. Handles always count atomically. Nothing else crosses
  threads, so the single-thread speed stays as it is.
- *Freeing elsewhere*: memory made by thread A can be freed by thread B (a slot value of a parallel loop, a
  moved value, a task result). The block's chunk names its thread; B pushes the block on A's remote list with
  one atomic exchange, and A takes the list back at its next slow allocation. A thread that ends gives its
  chunks to the next thread that starts.
- *Marks*: today's `tn_mark`/`tn_release` stay per thread. A task releases its whole memory when it ends,
  after its result was handed over; a parallel part releases at its end what it made and did not keep (slots,
  sums and line results are handed over first).

**Tests**: tests/pending/ (moves to tests/ok and tests/*.sh when built), every test also under
ThreadSanitizer (`clang -fsanitize=thread` on the C of `--release --emit-c`). **Benchmarks**: bench/threads/.

## Threads of modules (from claude/modules-net)

Servers and jobs follow the rule above without any new syntax.

A function that a module calls gets its own fresh values (a request, a socket), works on them, and returns.
There are no global variables in Fledge and no closures, so such a function reaches nothing that another
thread can change: its arguments, constants, and what it makes itself. Threads therefore share no Fledge
data, and a program has no data races without any locks. State that lives longer (users, counters, sessions)
goes into a `mutex` or channel given to the server, or into a file or database (`sqlite`, `postgres`).

```
use http

fn handle(r: http.Request) -> http.Response {
    if r.path == "/" {
        return http.text(200, "hello")
    }
    return http.text(404, "no page " + r.path)
}

fn main() {
    http.serve(8080, handle)?    // runs until the program ends
}
```

The handler is a function value (spec/functions.md) of type `fn(http.Request) -> http.Response`: a function
by name, as `handle` above, or an inline one, `r => http.text(200, greeting)`. Its captured values are read by
all threads of the server at once; arrays and maps among them are shared, so a handler must not change them.

### Threads of the HTTP server

- `http.serve(port, handler)` starts one thread per core (performance cores on Apple chips; `FLEDGE_HTTP_THREADS`
  sets the number). Each thread has its own event loop (kqueue on macOS, epoll on Linux), takes new connections
  from the shared listening socket, reads requests and calls the handler itself. No request moves between
  threads, so there is no queue and no lock on the way of a request.
- HTTP/1.1 with keep-alive and pipelining, `Content-Length` and chunked request bodies, `Expect: 100-continue`.
  Limits: 64 KB of headers (431), 64 MB of body (413), 60 s of silence in the middle of a request (closed).
- A handler that waits (a call of `http.get`, a database, `time.sleep`) holds up the other connections of its
  thread. For such servers raise `FLEDGE_HTTP_THREADS`, for example to 4 times the cores.
- `http.start(port, handler)` does the same but returns at once, with the port (0 takes a free one);
  `http.stop(server)` ends it. Tests use this with local servers.
- `websocket.serve` gives each connection a thread of its own for its whole life, so that a handler can wait in
  `websocket.receive`. It suits up to some thousands of open sockets.

### Memory of a request

Every thread has its own bump allocator (src/runtime.c), so allocation needs no lock. Before a call of the
handler the thread notes the place in its memory (`tn_mark`); after the answer is written it goes back there
(`tn_release`). All memory of a request is freed in one step, with no garbage collector and no pause. The same
holds for each run of a job.

The header maps of the request and of the answer keep their index outside the bump memory; the server frees
them after each answer (`tn_module_map_free`). Known limit: maps that a handler makes for itself, and array
data above 4 KB, come from malloc and are not freed this way (as in loops, see SPEC.md, Limits). A handler that
builds such values on every request makes the server grow.

### Errors in handlers and jobs

- A runtime error in a handler (index out of range, failed assert, int overflow, endless recursion) ends only
  that call. The server answers 500, writes the error as JSON to stderr with the request line, and goes on.
  The same for a job: the error is written, and an `every` job runs again at its next time.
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
| `tn_thread_init()` | once on each new thread: signal stack, so endless recursion is FDG1009 |
| `tn_guarded(f, arg)` | runs `f(arg)`; a runtime error inside returns its JSON instead of ending the program |
| `tn_mark()`, `tn_release(m)` | memory of one call |
| `tn_module_text`, `tn_module_struct`, `tn_module_map`, `tn_module_map_set`, `tn_module_map_entry`, `tn_module_map_free` | make, read and free Fledge values |

Fields of a struct are placed as `Layout::new` in src/ast.rs says: fields of 8 bytes in the order written,
then the smaller ones. Modules keep their structs simple so that the C side can rely on it, and test it.

### Choices

- **Own server, not a library.** Embeddable C servers are GPL (mongoose), large (civetweb, MIT, about 20000 lines),
  LGPL (libmicrohttpd) or big frameworks (h2o). A small HTTP/1.1 server (std/http.c, about 600 lines) with an
  event loop per thread is enough for Fledge, has no dependency, and is tested by tests/net/ok/http_test.fdg and
  tests/net.sh (malformed requests, pipelining, slow clients). TLS belongs in front of it (a proxy such as
  Caddy or nginx), as for most application servers.
- **Client on libcurl.** HTTP/1.1, HTTP/2, TLS, proxies, redirects and gzip come from the system: libcurl is part
  of macOS; on Linux `apt install libcurl4`. It is opened with dlopen on the first request, so programs that do
  not use the client need nothing. Mail (SMTP) goes through libcurl as well.
- **Thread per core, handler on the I/O thread**, like nginx and Go's net/http without goroutines. A pool of
  handler threads behind I/O threads would cost a hand-over per request; for the short handlers of typical
  services the inline call is faster, and threads that wait can be added with `FLEDGE_HTTP_THREADS`.
