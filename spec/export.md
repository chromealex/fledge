# Fledge as a C library

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`@export` marks a function that C and C++ call. `fledge build --release --lib static|shared` makes a library
of the program and a header for it. The program needs no `main`; a `main` it has is not exported.
This is how a C or C++ program moves code to Fledge piece by piece. The exported ABI is version 1, which a
library reports and a host checks; a 1.x release that has to change it gives it a new number (see Checking the
generated C ABI).

```
// physics.fdg
struct Vec3 {
	x: f32
	y: f32
	z: f32
}

@export fn step(ps: [Vec3], vs: [Vec3], dt: f32) {
	for i in 0..len(ps) {
		let p = ps[i]
		let v = vs[i]
		ps[i] = Vec3 { x: p.x + v.x * dt, y: p.y + v.y * dt, z: p.z + v.z * dt }
	}
}

@export(physics_version) fn version() -> str {
	return "1.0"
}
```

```
fledge build --release --lib static physics.fdg   # libphysics.a and physics.h
fledge build --release --lib shared physics.fdg   # libphysics.dylib, .so, or physics.dll and libphysics.dll.a
fledge build --lib static physics.fdg             # a debug library: checks what the host passes back
fledge build --lib static --asan physics.fdg      # the same with AddressSanitizer
```

`-o` names the library; the header goes next to it as `physics.h` (the name of the main file). The JSON
result lists in `"link"` what a host also links with a static library, such as `-lm -lpthread` and the
libraries of `link` lines. C files of `link "x.c"` become part of the library.

```c
#include "physics.h"
Vec3 ps[100], vs[100];
step((fl_arr_Vec3){ ps, 100 }, (fl_arr_Vec3){ vs, 100 }, 0.016f);
printf("%s\n", physics_version().ptr);
```

`@export fn name` gives the C function `name`; `@export(c_name) fn name` another name. C names that start with
`tn_`, `f_`, `fdg_`, `x_` or `fl_` belong to the runtime. Only exported names are global in the library, so two
Fledge libraries, static or shared, can be linked into one program.

## Types

| Fledge | C |
|---|---|
| `int long u64 f64 f32` | `int32_t int64_t uint64_t double float` |
| `bool`, `ptr` | `bool`, `void *` |
| enum without values `Shape` | `typedef uint8_t Shape` (uint16_t past 256 variants) and constants `Shape_Ball` |
| struct of numbers, bool, ptr, such enums and value structs | a C struct of the same name (two of one name: see Names), by value, in the field order Fledge keeps |
| `str` | `fl_str { const char *ptr; int64_t len; }`; given to Fledge, `len` -1 means up to the zero byte, and `fl_cstr(s)` makes one; from Fledge, a zero byte follows |
| `[T]`, T a number, bool, such an enum or a value struct | `fl_arr_T { T *ptr; int64_t len; }`, such as `fl_arr_f32`, `fl_arr_Vec3` |
| `[str]` | `fl_arr_str { fl_str *ptr; int64_t len; }` |
| `fn(A, B) -> R` | `fl_fn_A_B__R { R (*fn)(void *ctx, A, B); void *ctx; }`, such as `fl_fn_int__int`, `fl_fn_void__void` |
| `T?` parameter | `const T *`, NULL for none |
| result `T?` | `int32_t f(..., T *out)`: 0 and `*out` a value, 1 none; `out` may be NULL |
| result `T!`, `T!E`, `!` | `int32_t f(..., T *out)`: 0 done, 1 an error of `fail` (`physics_error()` is its text, `physics_error_code()` the variant of E or -1) |

- Use the default packing when including a generated header. It checks each struct's size, alignment and
  field offsets in the host. An `@c struct` keeps declaration order. Other structs order fields by alignment,
  largest first, and fields of equal alignment in declaration order. This rule is part of ABI 1.
  A mutable struct passed by value uses the alignment of its most aligned C field.
- An array parameter is C memory, not a copy: Fledge reads and changes the items in place. A `push`, `insert` or
  other growth copies the items into Fledge memory first; C keeps its own length.
- A struct whose fields are changed somewhere in the program is still passed by value. Arrays of it are not
  possible, as its items are not in place (spec/values.md); FDG0019 says so.
- Function values for C take and give numbers, bool, str, ptr, such enums and structs, and `[T]`. C calls one from Fledge as
  `f.fn(f.ctx, ...)`; Fledge calls one from C the same way, passing your `ctx` back.
- Module-level `let` globals that the library only reads, such as lookup tables, are set at the first call and
  read by every thread (spec/globals.md); an error in an initial value is the error of that call, and the next call
  tries again. An initial value that calls the library again through C gets FDG1020; it must not wait for another
  thread that calls the library, as that call waits until the globals are set. Other globals are not possible: keep
  such state in a struct of the host.
- Not possible: maps, enums with values, `i128`, nested arrays, `T?` parameters of arrays, generic functions (export a
  function with concrete types that calls one). FDG0019 names the reason.

## Errors

A runtime error (FDG1xxx) ends only the call. A function with a status gives 101; any other gives zero (zero
fields, a NULL `ptr`). `physics_error()` is then the error as JSON, as `fledge run` prints it, and stays until
the next call on the thread; after a call that worked it is NULL. `physics_on_error(handler, ctx)` gets every
runtime error of every thread. `exit` inside the library is FDG1016, not the end of the host. Endless recursion
crashes the host as in C, and so does a bad memory access in C code that Fledge calls: the library installs no signal
handlers and does not touch stdout buffering. For isolation, run Fledge in a process of its own.

The library leaves a failed call by a jump that unwinds nothing, and only over its own frames: a call that a callback makes
ends in that call. An exception of the host must not leave a callback. On Windows x64 the jump also works in a process with
Control Flow Guard, such as .NET, and it takes the skipped entries off a shadow stack.

## Memory

Each host thread has two arenas, and calls from the host take turns between them. A str, array or function
value that a call gives stays valid during the next call on the same thread, so it can be passed to it, and is
freed when the call after that one starts. The header says so above each function that gives one. Copy what you
keep longer, or use `keep` below.

A call that gives a number, bool, struct without `ptr` or nothing frees what it made when it returns, and what earlier
calls gave stays valid.
Such calls are cheap: about 8 ns, 13 ns with an array parameter, of which 3 ns are the `setjmp` of the C library
(x86-64, Linux, gcc). A function of only arithmetic on `long` and `f64`, which cannot stop, takes about 1 ns.

- `physics_keep()`: everything calls on this thread gave so far stays, until `physics_thread_end()`.
  For a function value that C stores, as a callback of an engine: make it, then keep.
- `physics_thread_end()`: frees all memory of this thread. Call it before a thread that called the library ends.

```c
fl_str name = physics_version();
step(ps, vs, 0.016f);
step(ps, vs, 0.016f);
printf("%s\n", name.ptr);         // wrong: freed when the second step began
fl_str kept = physics_version();
physics_keep();                    // right: stays until physics_thread_end()
```

A function that only computes (no memory, no calls of C, no recursion; numbers, value structs, arrays and texts up to 251
bytes in, a number, bool or value struct out) is called without an arena in a release library, which takes a few
nanoseconds. Such a call frees nothing, so results of earlier calls may live longer.

A function value that C calls frees nothing itself (Fledge functions that return a number free what they make);
what its calls keep stays with the arenas above. Calls from Fledge back into the library (a callback that calls
an exported function) free nothing either. A large string passed to an `extern fn` stays valid for that
call even when C calls back into the same library. Each nested call has its own temporary string buffers.
Calling `physics_thread_end()` during a call has no effect. Call it after control returns to the host.

## Memory of its own: objects that C holds

An object with state is a function value: the export makes a struct and gives back a function that captured it. C calls that
function for each operation, with a number that says which. For an object that lives as long as the thread, `keep` is
enough. Objects that come and go, or that go to another thread, get a memory each:

```
struct State {
	names: [str]
	total: long
}

@export fn open() -> fn(int, long) -> long {
	let s = State { names: [], total: 0 }
	return (what, x) => step(s, what, x)
}

fn step(s: State, what: int, x: long) -> long {
	var r: long = 0
	for _ in 0..1 { r = work(s, what, x) }   // what an operation makes and does not store goes with the round
	return r
}

fn work(s: State, what: int, x: long) -> long {
	if what==0 { push(s.names, $"object {x}") }
	s.total += x
	return s.total
}
```

```c
fl_memory *m = physics_memory_new(0);
fl_memory *before = physics_memory_use(m);
fl_fn_int_long__long f = open();
physics_memory_use(before);

before = physics_memory_use(m);            // around each operation
f.fn(f.ctx, 1, 20);
physics_memory_use(before);

physics_memory_free(m);                    // f and all that it holds are gone
```

- `physics_memory_new(bytes)`: a memory. `bytes` is about how much it will hold, for its first block; 0 if unknown.
- `physics_memory_use(m)`: from now on calls on this thread keep what they make in m; NULL is the usual memory. It gives what
  was used before, to be set again afterwards. A callback in the middle of a call may use another memory, or the same one.
- Nothing in it is freed when calls end, also not the results of exported functions called meanwhile: `keep` and
  `thread_end` do nothing while it is used. Functions that give a number still free what they made.
- `physics_memory_free(m)` frees all of it, on any thread, and gives 1. It gives 0 and frees nothing while a thread uses m or a
  callback has left a call in it.
- Any thread may use a memory, one at a time. Using one that another thread uses changes nothing and is an error:
  `physics_error()` says so, `physics_on_error` gets it, and `memory_use` gives what is still used. Tasks that
  an operation started must have ended before the memory goes.
- After `memory_free` the function value must not be called. A debug library finds that (FDG1031), as long as it still
  has the block among its last 64.

A function value also takes and gives arrays, of what an array parameter may have but `str`. C reads the arrays of an object in
place, without a copy: until an operation adds to them or replaces them. The object can tell C where they are:
`@export fn open(tell: fn([Spot], [u8])) -> fn(int, long) -> long`, with `s.tell(s.spots, s.bytes)` at the end of an operation.
An array that C passes to such a function value costs some bytes of the memory for each call.

Without the loop of one round, an operation that also stores something keeps all that it made. An array, map or struct that a
store replaces stays until the memory goes: free it with `delete s.rows` before `s.rows = []` (`fledge spec delete`), or write
over its items. A text cannot be deleted; one that changes often is better kept as a `[u8]`.

## Debug libraries

`fledge build --lib` without `--release` makes a debug library. It is meant for the tests of the host. Memory
of an expired result is not used again for the next 64 such blocks of memory (and at most 256 MB) of the thread.
It is filled with 0xDB bytes; blocks of 64 KB or more are made unreadable with `mprotect` instead (not on
Windows), so the host crashes when it reads them. Every str, array (also an item pointer given as `T?`),
`[str]` and function value that the host passes in is checked against that memory. Such a call stops with
FDG1031, which names the exported function, the parameter, the function whose result it was, and says to call
`physics_keep()`. A debug library also writes each runtime error to stderr, unless `physics_on_error` has a
handler. The checks see the memory of the same thread only, and a result older than those 64 blocks is no
longer recognised.

`--asan` builds the debug library with AddressSanitizer (link the host with `-fsanitize=address`, which the
JSON lists in `"link"`). Expired memory is then poisoned for ASan instead, so a read by the host is an ASan
report. FDG1031 still comes first when the host passes the value in.

A release library checks nothing: the same mistake reads memory that another call now uses. The cost of the
checks, on the 200,000-iteration loop of tests/export/host.c (400,000 calls of `greet` and `words`, each making
a str or a `[str]`), Apple M3 Ultra, 18 December 2026, median of 5 runs, measured while the machine was busy (load average
about 40, so these are rough): release 27 ms (67 ns a call), debug 39 ms (98 ns, 1.5 times), debug with
`--asan` 330 ms (12 times, mostly ASan itself).

## Checking the generated C ABI

The ABI has a number, now 1. Each library exposes a query that takes no arguments,
allocates nothing and leaves the last error and borrowed results intact. Compare it before the first
call that passes Fledge data. For a library built from `physics.fdg` the check is

```c
#include "physics.h"

int compatible(void) {
    return physics_abi_version() == FLEDGE_PHYSICS_ABI_VERSION;
}
```

The query returns `uint32_t`. A missing query or a different number means the host must stop before
calling an export. With `--prefix geo_` the names are `geo_abi_version` and `FLEDGE_GEO_ABI_VERSION`.
The number describes Fledge's C representation for the target. Library authors still need to version
their own functions and data types. Changing a parameter or adding a field to an exported struct can
break a host even if the compiler and ABI number stay the same.

ABI 1 covers the calling convention, the C types of the table above, the layout rule of structs, function
values, the error protocol (status 0, 1 and 101, `error`, `error_code`, `on_error`) and the lifetime rules
(`keep`, `thread_end`, two arenas a thread). A host compiled against the header of a library works with that
library rebuilt by a later Fledge of the same ABI number, as long as the library's own exports did not change.
Fledge changes none of these without a reason; a change to any of them gives the next number (ABI 2), and the
check above then stops an old host instead of letting it call wrongly. Adding a separately named entry point
leaves old clients compatible. tests/export/abi-v1 is a fixed copy of the declarations of tests/export/geo.fdg: tests/export.sh
compiles a C11 client against it before Fledge writes any header and links it with each new library, and
tests/export_langs.sh does the same for C++, Rust, Swift and C# hosts.

## Names: --prefix

Structs and enums keep their names. Where two that the library exports have the same one, each gets the name of its file
in front: `a.Vec3` and `b.Vec3` are `a_Vec3` and `b_Vec3`, `a_Mode_Fast`. If that is taken too, the folder comes
before the file (`x_a_Vec3`), and last a number behind it. So a second exported type of the same name renames the first one in C.

`--prefix geo_` puts `geo_` in front of every C name of the library: exported functions (`geo_add`), its own
functions (`geo_keep`, instead of the name of the file), structs and enums (`geo_Vec3`, `geo_Shape_Ball`), and
the array and function-value types made of them (`fl_arr_geo_Vec3`). `fl_str` and arrays of numbers keep their
names: they are the same in every library. Two libraries with types of the same name can then be used in one
program.

## C structs: @c

`@c struct` keeps the fields in the order written and places them as C does (each at its alignment, the size a
multiple of the largest), in compiled code, in the interpreter and in the header. So a struct that C or C++
already has can be passed as it is, also arrays of it in place:

```
@c struct Particle {
	alive: bool
	x: f64
	id: int
}

@export fn total(ps: [Particle]) -> f64 {
	var t = 0.0
	for p in ps {
		t = t + p.x
	}
	return t
}
```

```c
struct MyParticle { bool alive; double x; int32_t id; };   // an existing type of the host
total((fl_arr_Particle){ (Particle *)mine, n });
```

Its fields are numbers, bool, ptr, enums without values and value structs (FDG0019 otherwise). `@c value struct` is the same for a
value struct of any size: Fledge then also changes single fields of the items of C in place, `ps[i].x += 1.0`. Without `@c`,
Fledge orders fields largest first, which C reads the same way only through the header's struct.

## Threads

Any thread may call any exported function at any time, also many at once: each thread has its own memory.
`physics_init()` is optional and safe from any thread; the first call does it. Data of a call belongs to the
thread that made it: another thread may read it while it is valid, not change it. A function value made on one
thread may be called on another, as long as its thread keeps it (`physics_keep`). `parallel` loops and `spawn`
inside a call work as in a program.

## How it works

`src/export.rs` checks the exports and `@c` structs (FDG0019) and writes the header and a unit of C wrappers. A wrapper converts
the C values, calls the Fledge function under `sigsetjmp` (`tn_lib_enter` in src/runtime.c) and converts the
result. A static library is one object made with `cc -r`, in which only the exported names stay global (ld64
`-exported_symbols_list`, elsewhere `objcopy --keep-global-symbols`); a shared one is linked with an export list
(macOS), a version script (Linux) or `__declspec(dllexport)` (Windows). Units of libraries are compiled with
`-fvisibility=hidden`, `-fPIC`, and on Windows `-mcmodel=small` (no `.refptr` sections shared by two libraries). Tests: tests/export.sh with the C and
C++ hosts in tests/export. A debug library sets `tn_lib_check` from a constructor of that unit; its wrappers call
`tn_lib_chk` on what C passes in, and `tn_lib_retire` (src/runtime.c) moves an expired arena to the graves
instead of reusing it. Each call from the host starts in a chunk of its own (256 KB, aligned to 64 KB). With
`--asan` the program and the runtime are one unit compiled with `-fsanitize=address -O1`.
