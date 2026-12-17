# c: calling C

For libraries written in C: SQLite, zlib, image and audio codecs. `extern fn` and `link` work in any file; `use c` adds helpers for pointers.

```
link "z"                                        // libz: -lz; a C file of yours: link "vendor/tiny.c"
extern fn crc32(crc: u64, data: [u8], n: u32) -> u64
extern fn strlen(s: str) -> long
extern fn length(s: str) -> long = "strlen"     // another name in Fledge
```

An `extern fn` has no body. Its C function is found in the C library, libm, the `link` libraries and C files.

| Fledge | C |
|---|---|
| `int`, `long`, `u64`, `float`, `bool` | `int32_t`, `int64_t`, `uint64_t`, `double`, `bool` |
| `i8 u8 i16 u16 u32 f32` | the same C type; a value out of range stops the program (FDG1017) |
| `str` parameter | `const char *` to a copy that ends in a zero byte |
| `str` result | `const char *`, copied into a str; NULL gives "" |
| `[T]` parameter | address of the items, `T *`; C may change items, not the length; pass `len(a)` yourself |
| `ptr` | `void *`, any pointer or handle; only passed around |
| `fn(A, B) -> R` parameter | address of a function of yours, given by name: `extern fn each(f: fn(int), n: int)`, `each(show, 3)` |

Functions of `use c`:

| Call | Result |
|---|---|
| `c.null()`, `c.is_null(p)` | a null ptr; whether p is null |
| `c.text(p)` | copy of the zero-terminated text at p |
| `c.bytes(p, n)` | copy of n bytes at p, as `[u8]` |
| `c.write(p, b)` | copies the `[u8]` b to p |
| `c.alloc(n)`, `c.free(p)` | n zeroed bytes of C memory; give it back |
| `c.offset(p, n)`, `c.ptr_at(p, i)` | p + n bytes; pointer number i of a `void **` |
| `c.errno()` | errno after a failed call |

```
use c
link "z"
extern fn zlibVersion() -> str
extern fn compressBound(n: u64) -> u64

fn main() {
    print(zlibVersion())
    print(compressBound(1000))
}
```

Undefined (C can crash or corrupt the program): wrong types in an `extern fn`; C that keeps an address of a str or array after the call, or writes past its end; a `ptr` used after `free`. C may call a function it got as `fn(...)` from any thread (see spec/concurrency.md). Structs and variadic functions such as `printf` cannot be called; write a small C function for them. C that calls `exit` or crashes ends the program without a Fledge error.

Libraries come from the system: macOS `brew install sqlite`, Linux `apt install libsqlite3-dev`; pkg-config and Homebrew folders are searched. FDG0009: a library, C file or C function is missing.
