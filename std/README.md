# Standard modules

`use NAME` gives the standard module NAME when the program has no file NAME.fdg of its own.
Its code is built into the compiler, so a program needs nothing else, and pays only for the modules it uses.

## Files of a module

| File | What |
|---|---|
| `std/NAME.fdg` | the Fledge code; its items are `NAME.item` for the program, except undocumented C functions and functions and fields with a `ptr` (FDG0029) |
| `std/NAME/internal/core.fdg` | what the module keeps for itself: helpers and its C functions; other standard modules can use it (`use NAME/internal/core as NAME_core`), programs cannot (FDG0029). Not for `fixed`, `html`, `url` and `vector`, which are also packages of one file |
| `std/NAME.c` | optional C code; part of the runtime library (build.rs takes every `std/*.c`) |
| `std/lib/*.c` | C code that includes vendored libraries from `vendor/`; only in the runtime library, never pasted |
| `spec/modules/NAME.md` | the page that `fledge spec NAME` prints: what it is for, all functions, one example; at most 600 tokens |
| `src/stdlib.rs` | the registry: one line `module!("NAME"),` per module, and `internal!("NAME"),` when it has a core.fdg |
| `tests/ok/NAME.fdg` or `tests/NAME.sh` | tests; `tests/run.sh` runs them in all modes |
| `bench/modules/NAME/` | benchmarks, see bench/modules/README.md |

## Adding a module

1. Write `std/NAME.fdg`. Plain Fledge where that is fast enough. Tests in it are not run for programs that use
   the module, so put them in `tests/ok/NAME.fdg` (single file, runs through run, build and build --release).
2. For C code, write `std/NAME.c` and declare its functions in `std/NAME/internal/core.fdg`:

   ```
   // std/NAME.c
   #include <stdint.h>
   int64_t fdg_NAME_count(const char *s, int64_t n) { ... }

   // std/NAME/internal/core.fdg
   extern fn count(s: str, n: long) -> long = "fdg_NAME_count"

   // std/NAME.fdg
   use NAME/internal/core

   fn count(s: str) -> long {
       return core.count(s, long(len(s)))
   }
   ```

   - Name every function that Fledge calls `fdg_NAME_...`, and start its definition at the beginning of a line,
     with the return type on the same line: build.rs finds them that way. Everything else is `static`.
   - The file is compiled on its own into the runtime, and pasted after runtime.c into the C file of
     `fledge build --release`. So include the headers you need, and do not use names that start with `tn_`.
   - What the module finds out on its first use and keeps (a table, what the processor can do) goes between `tn_once` and
     `tn_once_end` of src/runtime.c: several threads may be first at once. A test: `first_use` in tests/threads.sh.
   - A `str` parameter followed by a `long` (its length) reaches C in place: no copy and no zero byte at the
     end, so C must read only those n bytes and keep no pointer. Binary results go into a `[u8]` that
     Fledge made (`array(n, 0)`), which `str(b)` turns into a str; a `str` result is read up to a zero byte.
   - Release builds compile the program in units. Small Fledge functions of a module are copied into each
     unit that calls them. To let clang inline the C as well, add the line `// fdg: inline` (small files
     only: each unit compiles it again) and declare file-level state `FDG_SHARED` instead of `static`,
     with the `#if` block of std/random.c; src/inline.rs explains it.
   - Only the C library and libm: the compiler itself links this code. A module for a system library
     (zlib, sqlite3) declares that library's functions with `extern fn` in its .fdg and adds `link "z"`.
   - Large vendored C (stb, miniaudio) goes to `vendor/NAME/` with its license, and is compiled by a file
     `std/lib/NAME.c` that includes it (`#include "stb/stb_image.h"`). That code is only in the runtime library:
     release builds of programs that use a standard module link it after their own C file. std/NAME.c declares
     the few functions it calls from there; Fledge calls only `fdg_` functions of std/NAME.c (image, audio).
   - Name each C function in `C_TABLE` of src/caps.rs with the capabilities it needs, or 0; a documented one that
     programs call directly also in `C_PUBLIC`, and public functions that need something in `TABLE`. A unit test
     fails when an entry is missing.
   - Programs can change every field of a struct. Check what C relies on, such as lengths and sizes, in the Fledge
     function that calls it (`assert`), and add the case to tests/std_private/cases.fdg.
   - Keep Linux working: guard platform code with `#ifdef __APPLE__` / `#ifdef __linux__`.
   - Types at the boundary are those of `extern fn`: see `fledge spec c`. A standard module may also pass its
     structs (the address of the fields, placed as `Layout::new` says); function values go to C as for any
     `extern fn` (`fledge spec c`); the runtime functions for this are at the end of src/runtime.c, see spec/concurrency.md. A C function cannot return arrays,
     maps or structs; fill an array that the Fledge side made (`array(n, 0)`) and passes in.
3. Write `spec/modules/NAME.md` and add `module!("NAME"),` to `src/stdlib.rs`, in alphabetical order.
4. Build with `cargo build --release`; `fledge spec NAME` shows the page; `bash tests/run.sh` must pass.
5. Add the benchmarks: `bench/modules/NAME/`, results in `bench/modules/README.md`.

Errors in a module are the module's bug: users cannot fix them, and `fledge fix` never writes there.
A runtime error inside a module names the file `<std>/NAME.fdg`.

The module `c` (std/c.fdg, std/c.c) is the example: pointers for programs that call C.

## Standalone packages

From the repository root, run `python3 tools/std_packages.py NEW_DIRECTORY 0.1.0` to stage
HTML, URL, fixed-point and vector packages. Pick a new version for changes. The script needs a
new directory and writes source, tests, documentation, a license and a manifest for each module.
No repository, tag or index entry is created. Run `fledge test checks.fdg` inside each directory.
The tests in `tests/index_repo.sh` exercise this export without network access.

For the release check, run `python3 tools/check_public_packages.py` from the root with a release
compiler. It contacts the public index, checks the hashes of the five initial packages and runs
a program built from vendored sources with an empty cache. It never writes to the live index.
