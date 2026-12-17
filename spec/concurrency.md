# Concurrency: many connections, work later

Fledge has no threads, locks or shared variables in the language. Programs that serve many clients or run work
on a timer use modules: `http.serve`, `websocket.serve` and `jobs.every` call a plain function of the program on
threads of their own. This page says how, so that such programs stay as simple as the rest of Fledge.

## The rule

A function that a module calls gets its own fresh values (a request, a socket), works on them, and returns.
There are no global variables in Fledge and no closures, so such a function reaches nothing that another
thread can change: its arguments, constants, and what it makes itself. Threads therefore never share Fledge
data, and a program has no data races without any locks. State that lives longer (users, counters, sessions)
goes into a file or a database (`sqlite`, `postgres`), which handle many writers themselves.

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

## Threads of the HTTP server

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

## Memory

Every thread has its own bump allocator (src/runtime.c), so allocation needs no lock. Before a call of the
handler the thread notes the place in its memory (`tn_mark`); after the answer is written it goes back there
(`tn_release`). All memory of a request is freed in one step, with no garbage collector and no pause. The same
holds for each run of a job.

The header maps of the request and of the answer keep their index outside the bump memory; the server frees
them after each answer (`tn_module_map_free`). Known limit: maps that a handler makes for itself, and array
data above 4 KB, come from malloc and are not freed this way (as in loops, see SPEC.md, Limits). A handler that
builds such values on every request makes the server grow.

## Errors

- A runtime error in a handler (index out of range, failed assert, int overflow, endless recursion) ends only
  that call. The server answers 500, writes the error as JSON to stderr with the request line, and goes on.
  The same for a job: the error is written, and an `every` job runs again at its next time.
- `exit(code)` in a handler ends the whole program.
- Calls over the network can fail and return `T!` (spec/errors.md): `let r = http.get(url)?`.
- Parallel loops of release builds run on the calling thread when they are inside a handler or a job.

## jobs

`jobs.every(seconds, task)` and `jobs.after(seconds, task)` run `fn task()` on one scheduler thread, one task
after the other, each with its own memory. A slow task delays the next ones; a run of `every` that was missed
is skipped, not made up. `jobs.wait()` blocks until no job is left. The program ends when `main` returns, also
with jobs waiting, so a program of only jobs ends with `jobs.wait()`; one with a server keeps running in
`http.serve`.

## How a module does it (std/*.c)

C code of a module uses these functions of the runtime (end of src/runtime.c):

| Function | Use |
|---|---|
| `tn_thread_init()` | once on each new thread: signal stack, so endless recursion is FDG1009 |
| `tn_guarded(f, arg)` | runs `f(arg)`; a runtime error inside returns its JSON instead of ending the program |
| `tn_mark()`, `tn_release(m)` | memory of one call |
| `tn_module_text`, `tn_module_struct`, `tn_module_map`, `tn_module_map_set`, `tn_module_map_entry`, `tn_module_map_free` | make, read and free Fledge values |

Fields of a struct are placed as `Layout::new` in src/ast.rs says: fields of 8 bytes in the order written,
then the smaller ones. Modules keep their structs simple so that the C side can rely on it, and test it.

## Choices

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
