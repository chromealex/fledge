# c: calling C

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

`use c`:

| Call | Result |
|---|---|
| `c.null()`, `c.is_null(p)` | a null ptr; whether p is null |
| `c.text(p)` | copy of the zero-terminated text at p |
| `c.bytes(p, n)`, `c.write(p, b)` | n bytes at p as `[u8]`; copy b to p |
| `c.alloc(n)`, `c.free(p)` | n zeroed bytes of C memory; free it |
| `c.offset(p, n)`, `c.ptr_at(p, i)` | p + n bytes; item i of a `void **` |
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

Undefined: wrong types in an `extern fn`; C that keeps the address of a str or array after the call, or writes past its end; a `ptr` used after `free`. C may call a function value it got, also from another thread while the program runs (spec/concurrency.md); `fledge run --interpret` cannot give one to C. Structs by value and variadic functions (`printf`) are not possible: wrap them in a small C function. C that crashes or calls `exit` ends the program without a Fledge error.

Libraries come from the system (macOS: `brew install sqlite`; Linux: `apt install libsqlite3-dev`), found through pkg-config, Homebrew and the usual folders. FDG0009: a library, C file or C function is missing.
