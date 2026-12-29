# c: calling C

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For libraries written in C: SQLite, zlib, codecs. `extern fn` and `link` work in any file; `use c` adds pointer helpers.

```
link "z"                                     // libz, as -lz; a C file of yours: link "vendor/tiny.c"
extern fn crc32(crc: u64, data: [u8], n: u32) -> u64
extern fn length(s: str) -> long = "strlen"  // another name in Fledge
```

An `extern fn` has no body. Its C function comes from libc, libm, the `link` libraries or C files.

| Fledge | C |
|---|---|
| `int long u64 f64 bool` | `int32_t int64_t uint64_t double bool` |
| `i8 u8 i16 u16 u32 f32` | the same; a value out of range stops (FDG1017) |
| `str` parameter | `const char *` to a copy with a zero byte at the end, always. C that stops at the first zero byte sees less of a text that has one inside: pass `len(s)` too |
| `str` result | `const char *`, copied; NULL gives "" |
| `[T]` parameter | `T *` to the items; C may change them, not the length; pass `len(a)` |
| `ptr` | `void *`: a pointer or handle, only passed around and stored |
| `fn(A, B) -> R` parameter | `void *f`, a function value (spec/functions.md): call `((R (*)(void *, A, B)) *(void **)f)(f, a, b)` |
| struct result | a C struct by value: fields in the order written, of the types above other than `str`, `[T]` and `fn`, or such structs |

A struct result is a copy of what C returned, with C's layout and the registers of the platform (arm64,
x86-64, Windows): `CGRect` of four `f64`, `NSRange` of two `u64`, `div_t` of two `int`. Its fields are numbers,
`bool`, `ptr` or structs of those; it has at least one field. A struct is no parameter of `extern fn`: pass the
fields.

```
struct Div { quot: int, rem: int }
extern fn div(a: int, b: int) -> Div

fn main() {
	let d = div(17, 5)
	print($"{d.quot} {d.rem}")  // 3 2
}
```

`use c`:

| Call | Result |
|---|---|
| `c.null()`, `c.is_null(p)` | a null ptr; whether p is null |
| `c.text(p)` | copy of the zero-terminated text at p |
| `c.bytes(p, n)`, `c.write(p, b)` | n bytes at p as `[u8]`; copy b to p |
| `c.alloc(n)`, `c.free(p)` | n zeroed bytes of C memory; free it |
| `c.offset(p, n)`, `c.ptr_at(p, i)` | p + n bytes; item i of a `void **` |
| `c.u32_at(p, i)`, `c.u64_at(p, i)`, `c.f32_at(p, i)` | item i of an array of such numbers: a long, a long, an f32 |
| `c.set_u32_at(p, i, v)`, `c.set_u64_at`, `c.set_f32_at`, `c.copy_mem(to, from, n)` | writes item i, a long for the first two; copies n bytes |
| `c.errno()` | errno after a failed call |

```
use c
extern fn getenv(name: str) -> ptr

fn main() {
	let home = getenv("HOME")
	if !c.is_null(home) {
		print(c.text(home))
	}
}
```

A value with a `ptr` in it stays on the thread that made it: passing it to a task, a channel, a mutex, parallel code, a
job, a server or a timer is FDG0012, as a C library may not allow calls from several threads and nothing knows who
still uses its object. Let one task own the object and the others send it requests:

```
link "c"

extern fn malloc(n: long) -> ptr
extern fn free(p: ptr)
extern fn memset(p: ptr, c: int, n: long) -> ptr

struct Buffer {
	p: ptr
	n: long
}

struct Job {
	byte: int
	answer: chan[int]
}

// the only code that touches the buffer
fn owner(jobs: chan[Job]) -> int {
	let b = Buffer { p: malloc(64), n: 64 }
	var done = 0
	while true {
		if let j = receive(jobs) {
			memset(b.p, j.byte, b.n)
			done++
			send(j.answer, j.byte*2)
		} else {
			free(b.p)
			return done
		}
	}
	return done
}

fn ask(jobs: chan[Job], k: int) -> int {
	let answer: chan[int] = channel(1)
	send(jobs, Job { byte: k, answer })
	return receive(answer)??-1
}

fn main() {
	let jobs: chan[Job] = channel(16)
	let o = spawn owner(jobs)
	var tasks: [task[int]] = []
	for k in 0..4 { push(tasks, spawn ask(jobs, k)) }
	for t in tasks { print(wait(t)) }
	close(jobs)
	print(wait(o))
}
```

The fields beside the `ptr` (`b.n`) may be read anywhere. The databases of `sqlite` and `postgres` are made for
threads and may be shared.

## A thread-safe C library (experimental)

In the file that binds one library, add `threadsafe` after its `link` and use a separate empty struct as a
tag for each kind of handle. The library author promises that the same object supports concurrent calls.

```
link "counter" threadsafe

struct Counter {}

extern fn open() -> shared_ptr[Counter] = "counter_open"
extern fn add(c: shared_ptr[Counter], n: int) = "counter_add"
extern fn read(c: shared_ptr[Counter]) -> int = "counter_read"
extern fn release(c: shared_ptr[Counter]) = "counter_free"

fn main() {
    let c = open()
    parallel for i in 0..1000 { add(c, 1) }
    assert read(c)==1000
    release(c)
}
```

The C ABI of `shared_ptr[Counter]` is `void *`. A task may receive it and return it. Copies refer to the same
C object. The tag is part of the type and occupies no storage. A client importing `counter` spells the type
`shared_ptr[counter.Counter]`. See `tests/ffi/shared` for a working binding and its C implementation.

- Only the binding file may declare C functions with that tag. It has exactly one `link`. The declaration is
  a promise about the C symbols it binds. The linker resolves symbols normally.
- The other arguments and result of such a function can be numbers, bools, strings or tagged handles.
  Ordinary `ptr`, arrays, Objective-C objects and callbacks cannot be mixed into this signature.
  Ordinary `ptr` values from the very same library still stay on their thread. There is no conversion
  between `ptr` and a tagged handle, or between two tags.
- The C code must synchronize access, validate null handles as needed and keep the object alive. The caller
  must wait for **all** users before releasing it, including tasks, jobs and callbacks. Fledge supplies no
  reference count or automatic destructor. Marking an unsafe library, or calling through a dangling handle,
  gives undefined behavior.

Undefined: wrong types in an `extern fn`; C that keeps the address of a str or array after the call, or writes past its end; a `ptr` used after `free`. C may call a function value it got, also from another thread while the program runs (spec/concurrency.md). The compiler does not see threads that C starts itself, so what such a function value captured, also a `ptr`, must be safe to use there; `fledge run --interpret` cannot give one to C. Structs by value and variadic functions (`printf`) are not possible: wrap them in a small C function. C that crashes or calls `exit` ends the program without a Fledge error.

Libraries come from the system (macOS: `brew install sqlite`; Linux: `apt install libsqlite3-dev`), found through pkg-config, Homebrew and the usual folders. FDG0009: a library, C file or C function is missing.
