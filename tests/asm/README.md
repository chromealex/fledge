# Plain versions of the hand-written vector code

| File | What |
|---|---|
| `ref.fdg` | the plain versions: one item at a time, from the definition of the format, no code or tables shared with the C |
| `refs.txt` | which vector function each one stands for, and the few that need none, with the reason |
| `diff.fdg` | both on the same input: published test vectors, every length from 0 to 140, hard values, random data |
| `shim.c`, `parts.py` | call the product's C with each buffer against a page that can't be read or written |
| `scan.py` | finds vector code that `refs.txt` does not name |
| `fuzz.c`, `prelude.h` | the older test of `tests/asm.sh`: vector code against the C next to it, with sanitizers |

`tests/asm_ref.sh` runs it as part of `tests/run.sh`; `tests/asm_ref.sh target/release/fledge 600` goes on for ten
minutes with new input and prints the seed of a failure. CI covers x86-64 (Linux, Windows)
and ARM64 (Linux, macOS), every night with ten minutes of new input (.github/workflows/nightly.yml).

New vector code: add a plain version to `ref.fdg`, a wrapper to `shim.c`, a test of both to `diff.fdg` and a line to
`refs.txt`. To see that the test works, break the vector code in one place and run it.
