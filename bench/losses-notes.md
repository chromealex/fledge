## Why some rows are not won

Written by hand in bench/losses-notes.md; bench/losses.py adds it to the end of LOSSES.md.

**matrix multiply, ASM ARM opt.** The gap has two parts, separated with variants of the same program (M3 Ultra,
best of 15 interleaved runs, 19 December 2026, load 27; all print the same sum):

| variant | rounding | seconds |
|---|---|---:|
| asm opt: 4 x 8 elements of `c` kept in registers, `k` innermost | fused multiply-add | 0.032 |
| the same asm with `fmul` and `fadd` | exact | 0.049 |
| C with the same blocks written by hand, `clang -O3` | fused | 0.031 |
| C with the same blocks, `clang -O3 -ffp-contract=off` | exact | 0.052 |
| the C program of the table, `clang -O3` | fused | 0.076 |
| the C program of the table, `clang -O3 -ffp-contract=off` | exact | 0.076 |
| Fledge release | exact | 0.077 |

- `clang -O3` joins a multiplication and an addition into one fused instruction on ARM by default, so the C and C++
  rows of the table have it. In the plain loop it changes nothing: each step waits for loads and stores of `c`.
- Keeping a block of `c` in registers is worth about 1.5x with exact rounding. Only on top of that does fusing
  help, another 1.6x.
- Fledge rounds each operation, so that a program prints the same in every mode and on every machine, and has no
  switch for fusing. With exact rounding even the hand-written asm needs 0.049 s, so this row cannot be won; about
  0.05 s is the goal of the loop optimisation that is being worked on (branch claude/loop-blocking).

**collatz, ASM ARM opt.** The asm does all halvings in a row at once (count the trailing zeros, shift), an algorithm
other than the one in the source of all the other languages. Fledge ties with Rust, C and C++.

**sieve, ASM ARM opt.** The asm splits the loop by hand and counts with vector code. Fledge is the fastest of the
compiled languages.

**words, C.** The C program does less than the other languages' versions, which the README notes: it writes the text
into one buffer, while the others make a text for each of the 3 million words and join them. Fledge is the fastest of
those that do. Unofficial numbers of 19 December (M3 Ultra, load 45, best of 15 interleaved runs):

| variant | seconds |
|---|---:|
| C, the program of the table | 0.088 |
| Fledge, the program of the table | 0.166 |
| the same, with the text written directly, as in C | 0.126 |
| the same two with `split` in a `for` that makes no array (claude/memory-footprint) | 0.149 and 0.109 |

The last line is provisional: that commit (4f879829) has a memory error and is being corrected.

Written as in C the row would still be lost, so the program stays the same as in Rust and Go. What is left in that
variant, measured inside the program: making the text 35 against 26 ms, counting 63 against 54, sorting 7.5 against 2.7.
